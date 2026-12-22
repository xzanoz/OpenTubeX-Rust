//! The channel and hashtag branches of `parseListItem` in
//! `src/renderer/helpers/api/local.js` (`GameCard`,
//! `GridChannel`, `Channel`, and `HashtagTile`), plus the
//! dispatch table that routes every other node type to its
//! already ported parser. These branches were left with the
//! caller.
//!
//! Caller boundary: the youtubei.js nodes stay with the
//! caller, which hands in the fields these branches read and
//! resolves `getAuthorVerification` (ported in
//! `verified_badges`) itself. A game card without box art
//! throws in the source (`box_art.at(0).url`); here that
//! thumbnail is `None`. Counts use the English compact
//! abbreviations of `parseCompactNumber`, as in
//! `local_hashtag_header`. No JavaScript unit test covers
//! these branches directly, so the tests follow the source.

/// Where `parseListItem` sends a node type. `None` from
/// [`list_item_route`] is the source's implicit `undefined`
/// for a type it does not know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListItemRoute {
    /// `parseLocalListVideo`
    ListVideo,
    /// The `GameCard` branch here.
    GameCard,
    /// The `GridChannel` branch here.
    GridChannel,
    /// The `Channel` branch here.
    Channel,
    /// The `HashtagTile` branch here.
    HashtagTile,
    /// `parseShort`
    Short,
    /// `parseLocalListPlaylist`
    ListPlaylist,
    /// `parseLocalCommunityPost`
    CommunityPost,
    /// `parseLockupView`
    LockupView,
}

/// The `parseListItem` switch on the node's `type`.
pub fn list_item_route(node_type: &str) -> Option<ListItemRoute> {
    Some(match node_type {
        "Movie" | "Video" | "GridVideo" | "GridMovie" | "VideoCard" => ListItemRoute::ListVideo,
        "GameCard" => ListItemRoute::GameCard,
        "GridChannel" => ListItemRoute::GridChannel,
        "Channel" => ListItemRoute::Channel,
        "HashtagTile" => ListItemRoute::HashtagTile,
        "ReelItem" | "ShortsLockupView" => ListItemRoute::Short,
        "CompactStation" | "GridPlaylist" | "Playlist" => ListItemRoute::ListPlaylist,
        "Post" => ListItemRoute::CommunityPost,
        "LockupView" => ListItemRoute::LockupView,
        _ => return None,
    })
}

/// A channel object as these branches return it. `videos`
/// and `subscribers` are `None` for the source's `null` (and
/// its `NaN` counts); `is_game` is only set for a game card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListItemChannel {
    pub thumbnail: Option<String>,
    pub name: String,
    pub id: String,
    pub subscribers: Option<i64>,
    pub videos: Option<i64>,
    pub handle: Option<String>,
    pub description_short: Option<String>,
    pub is_game: bool,
}

/// A `GameCard` node, reduced to the fields its branch
/// reads: the game's box-art URLs, title, and browse ID.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameCard {
    pub box_art_urls: Vec<String>,
    pub title: String,
    pub browse_id: String,
}

/// A `GridChannel` node, reduced to the fields its branch
/// reads. `subscribers_text` is `subscribers?.text`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GridChannel {
    pub subscribers_text: Option<String>,
    pub video_count_text: String,
    pub best_thumbnail_url: Option<String>,
    pub author_name: String,
    pub author_id: String,
    pub description_snippet: Option<String>,
}

/// A `Channel` node, reduced to the fields its branch
/// reads. The count texts come with their `isEmpty()`
/// answers, which the branch checks separately from the
/// text. The old and new response shapes swap which count
/// field holds the handle and the subscribers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelItem {
    pub subscriber_count_text: Option<String>,
    pub subscriber_count_empty: bool,
    pub video_count_text: Option<String>,
    pub video_count_empty: bool,
    pub best_thumbnail_url: Option<String>,
    pub author_name: String,
    pub author_id: String,
    pub description_snippet: String,
}

/// A `HashtagTile` node, reduced to the fields its branch
/// reads, count texts with their `isEmpty()` answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HashtagTile {
    pub hashtag_text: String,
    pub video_count_text: Option<String>,
    pub video_count_empty: bool,
    pub channel_count_text: Option<String>,
    pub channel_count_empty: bool,
}

/// The hashtag object the branch returns; a count is `None`
/// for the source's `null` when its text is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListItemHashtag {
    pub title: String,
    pub video_count: Option<i64>,
    pub channel_count: Option<i64>,
}

/// English compact abbreviations, longest first so `million`
/// wins over `m`, as in `local_hashtag_header`.
const ABBREVIATIONS: [(&str, u32); 8] = [
    ("thousand", 3),
    ("million", 6),
    ("billion", 9),
    ("trillion", 12),
    ("k", 3),
    ("m", 6),
    ("b", 9),
    ("t", 12),
];

/// `parseCompactNumber` for English texts such as `1.2M`.
fn parse_compact_number(text: &str) -> Option<i64> {
    let normalized = text.trim().to_lowercase();
    let bytes = normalized.as_bytes();
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() {
            continue;
        }
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let integer = &normalized[start..end];
        let mut fraction = "";
        let mut separator = None;
        if end < bytes.len()
            && matches!(bytes[end], b'.' | b',')
            && bytes.get(end + 1).is_some_and(u8::is_ascii_digit)
        {
            separator = Some(bytes[end]);
            let fraction_start = end + 1;
            end = fraction_start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            fraction = &normalized[fraction_start..end];
        }
        let after_number = normalized[end..].trim_start();
        for (abbreviation, exponent) in ABBREVIATIONS {
            let Some(rest) = after_number.strip_prefix(abbreviation) else {
                continue;
            };
            if rest.chars().next().is_some_and(char::is_alphabetic) {
                continue;
            }
            let is_fraction =
                !fraction.is_empty() && (separator == Some(b'.') || fraction.len() != 3);
            let digits = format!("{integer}{fraction}");
            let scale = exponent as i64
                - if is_fraction {
                    fraction.len() as i64
                } else {
                    0
                };
            let value: i64 = digits.parse().ok()?;
            return Some(if scale >= 0 {
                value * 10_i64.pow(scale as u32)
            } else {
                (value as f64 / 10_f64.powi(-scale as i32)).round() as i64
            });
        }
    }
    None
}

/// `parseLocalSubscriberCount`: the compact number, else
/// `extractNumberFromString`'s digits only; `None` is `NaN`.
pub fn parse_local_subscriber_count(text: &str) -> Option<i64> {
    parse_compact_number(text).or_else(|| {
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        digits.parse().ok()
    })
}

/// `extractNumberFromString`: `parseInt` of the digits only.
fn extract_number(text: &str) -> Option<i64> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// A protocol-relative thumbnail URL made absolute, as the
/// branches' `replace(/^\/\//, 'https://')` does.
fn absolute_thumbnail(url: Option<&str>) -> Option<String> {
    url.map(|url| match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    })
}

/// The `GameCard` branch: a game as a channel, with its
/// first box art as the thumbnail.
pub fn parse_game_card(card: &GameCard) -> ListItemChannel {
    ListItemChannel {
        thumbnail: absolute_thumbnail(card.box_art_urls.first().map(String::as_str)),
        name: card.title.clone(),
        id: card.browse_id.clone(),
        is_game: true,
        ..Default::default()
    }
}

/// The `GridChannel` branch. Its handle is always `null`,
/// and an empty subscribers text leaves the count `null`.
pub fn parse_grid_channel(channel: &GridChannel) -> ListItemChannel {
    ListItemChannel {
        thumbnail: absolute_thumbnail(channel.best_thumbnail_url.as_deref()),
        name: channel.author_name.clone(),
        id: channel.author_id.clone(),
        subscribers: channel
            .subscribers_text
            .as_deref()
            .filter(|text| !text.is_empty())
            .and_then(parse_local_subscriber_count),
        videos: extract_number(&channel.video_count_text),
        handle: None,
        description_short: channel.description_snippet.clone(),
        is_game: false,
    }
}

/// The `Channel` branch. When the subscriber-count text is
/// the handle (the new shape), the subscribers hide in the
/// video-count field and the video count stays `null`;
/// otherwise (the old shape) each field means what it says.
pub fn parse_channel_item(channel: &ChannelItem) -> ListItemChannel {
    let (subscribers, videos, handle) = if channel
        .subscriber_count_text
        .as_deref()
        .is_some_and(|text| text.starts_with('@'))
    {
        let subscribers = if channel.video_count_empty {
            None
        } else {
            channel
                .video_count_text
                .as_deref()
                .and_then(parse_local_subscriber_count)
        };
        (subscribers, None, channel.subscriber_count_text.clone())
    } else {
        let videos = channel.video_count_text.as_deref().and_then(extract_number);
        let subscribers = if channel.subscriber_count_empty {
            None
        } else {
            channel
                .subscriber_count_text
                .as_deref()
                .and_then(parse_local_subscriber_count)
        };
        (subscribers, videos, None)
    };
    ListItemChannel {
        thumbnail: absolute_thumbnail(channel.best_thumbnail_url.as_deref()),
        name: channel.author_name.clone(),
        id: channel.author_id.clone(),
        subscribers,
        videos,
        handle,
        description_short: Some(channel.description_snippet.clone()),
        is_game: false,
    }
}

/// The `HashtagTile` branch.
pub fn parse_hashtag_tile(tile: &HashtagTile) -> ListItemHashtag {
    let count = |text: &Option<String>, empty: bool| {
        if empty {
            None
        } else {
            text.as_deref().and_then(parse_local_subscriber_count)
        }
    };
    ListItemHashtag {
        title: tile.hashtag_text.clone(),
        video_count: count(&tile.video_count_text, tile.video_count_empty),
        channel_count: count(&tile.channel_count_text, tile.channel_count_empty),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_routes_every_known_type() {
        for node_type in ["Movie", "Video", "GridVideo", "GridMovie", "VideoCard"] {
            assert_eq!(list_item_route(node_type), Some(ListItemRoute::ListVideo));
        }
        assert_eq!(list_item_route("GameCard"), Some(ListItemRoute::GameCard));
        assert_eq!(
            list_item_route("GridChannel"),
            Some(ListItemRoute::GridChannel)
        );
        assert_eq!(list_item_route("Channel"), Some(ListItemRoute::Channel));
        assert_eq!(
            list_item_route("HashtagTile"),
            Some(ListItemRoute::HashtagTile)
        );
        for node_type in ["ReelItem", "ShortsLockupView"] {
            assert_eq!(list_item_route(node_type), Some(ListItemRoute::Short));
        }
        for node_type in ["CompactStation", "GridPlaylist", "Playlist"] {
            assert_eq!(
                list_item_route(node_type),
                Some(ListItemRoute::ListPlaylist)
            );
        }
        assert_eq!(list_item_route("Post"), Some(ListItemRoute::CommunityPost));
        assert_eq!(
            list_item_route("LockupView"),
            Some(ListItemRoute::LockupView)
        );
        assert_eq!(list_item_route("Shelf"), None);
        assert_eq!(list_item_route(""), None);
    }

    #[test]
    fn game_card_is_a_channel_with_its_first_box_art() {
        let parsed = parse_game_card(&GameCard {
            box_art_urls: vec![
                "//example/box.jpg".to_string(),
                "//example/box2.jpg".to_string(),
            ],
            title: "A Game".to_string(),
            browse_id: "UCgame".to_string(),
        });
        assert_eq!(parsed.thumbnail.as_deref(), Some("https://example/box.jpg"));
        assert_eq!(parsed.name, "A Game");
        assert_eq!(parsed.id, "UCgame");
        assert!(parsed.is_game);
        assert_eq!(parsed.subscribers, None);
        assert_eq!(parsed.handle, None);

        let parsed = parse_game_card(&GameCard::default());
        assert_eq!(parsed.thumbnail, None);
        assert!(parsed.is_game);
    }

    #[test]
    fn grid_channel_reads_its_counts_and_has_no_handle() {
        let parsed = parse_grid_channel(&GridChannel {
            subscribers_text: Some("1.2M subscribers".to_string()),
            video_count_text: "345 videos".to_string(),
            best_thumbnail_url: Some("//example/avatar.jpg".to_string()),
            author_name: "Studio".to_string(),
            author_id: "UCstudio".to_string(),
            description_snippet: Some("About".to_string()),
        });
        assert_eq!(parsed.subscribers, Some(1_200_000));
        assert_eq!(parsed.videos, Some(345));
        assert_eq!(parsed.handle, None);
        assert_eq!(
            parsed.thumbnail.as_deref(),
            Some("https://example/avatar.jpg")
        );
        assert_eq!(parsed.description_short.as_deref(), Some("About"));
        assert!(!parsed.is_game);
    }

    #[test]
    fn grid_channel_empty_subscribers_text_is_null() {
        let mut channel = GridChannel {
            video_count_text: "videos".to_string(),
            ..Default::default()
        };
        assert_eq!(parse_grid_channel(&channel).subscribers, None);
        channel.subscribers_text = Some(String::new());
        let parsed = parse_grid_channel(&channel);
        assert_eq!(parsed.subscribers, None);
        assert_eq!(parsed.videos, None);
        assert_eq!(parsed.thumbnail, None);
    }

    fn channel_item() -> ChannelItem {
        ChannelItem {
            subscriber_count_text: Some("@studio".to_string()),
            subscriber_count_empty: false,
            video_count_text: Some("3.4K subscribers".to_string()),
            video_count_empty: false,
            best_thumbnail_url: Some("//example/avatar.jpg".to_string()),
            author_name: "Studio".to_string(),
            author_id: "UCstudio".to_string(),
            description_snippet: "About".to_string(),
        }
    }

    #[test]
    fn channel_new_shape_hides_subscribers_in_the_video_count() {
        let parsed = parse_channel_item(&channel_item());
        assert_eq!(parsed.handle.as_deref(), Some("@studio"));
        assert_eq!(parsed.subscribers, Some(3400));
        assert_eq!(parsed.videos, None);
        assert_eq!(parsed.description_short.as_deref(), Some("About"));
    }

    #[test]
    fn channel_new_shape_without_a_count_has_no_subscribers() {
        let mut channel = channel_item();
        channel.video_count_empty = true;
        channel.video_count_text = Some(String::new());
        let parsed = parse_channel_item(&channel);
        assert_eq!(parsed.handle.as_deref(), Some("@studio"));
        assert_eq!(parsed.subscribers, None);
    }

    #[test]
    fn channel_old_shape_reads_each_field_as_named() {
        let mut channel = channel_item();
        channel.subscriber_count_text = Some("5.6M subscribers".to_string());
        channel.video_count_text = Some("789 videos".to_string());
        let parsed = parse_channel_item(&channel);
        assert_eq!(parsed.handle, None);
        assert_eq!(parsed.subscribers, Some(5_600_000));
        assert_eq!(parsed.videos, Some(789));

        channel.subscriber_count_empty = true;
        channel.subscriber_count_text = Some(String::new());
        let parsed = parse_channel_item(&channel);
        assert_eq!(parsed.subscribers, None);
        assert_eq!(parsed.videos, Some(789));
    }

    #[test]
    fn hashtag_tile_counts_are_null_when_empty() {
        let parsed = parse_hashtag_tile(&HashtagTile {
            hashtag_text: "#music".to_string(),
            video_count_text: Some("47M videos".to_string()),
            video_count_empty: false,
            channel_count_text: Some("5.6M channels".to_string()),
            channel_count_empty: false,
        });
        assert_eq!(parsed.title, "#music");
        assert_eq!(parsed.video_count, Some(47_000_000));
        assert_eq!(parsed.channel_count, Some(5_600_000));

        let parsed = parse_hashtag_tile(&HashtagTile {
            hashtag_text: "#new".to_string(),
            video_count_text: Some(String::new()),
            video_count_empty: true,
            channel_count_text: None,
            channel_count_empty: true,
        });
        assert_eq!(parsed.video_count, None);
        assert_eq!(parsed.channel_count, None);
    }
}
