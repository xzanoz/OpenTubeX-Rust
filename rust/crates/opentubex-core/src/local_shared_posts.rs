//! Port of `parseLocalCommunityPosts`, `parseLocalCommunityPost`,
//! `parseLocalPostText`, `fixProtocolRelativeThumbnails` and
//! `parseLocalAttachment` in
//! `src/renderer/helpers/api/local-feed-parsers.js`, plus the channel-name
//! choice of `parseLocalChannelHeader` / `getOriginalChannelProfile`.
//! Tests mirror `tests/unit/local-shared-posts.test.mjs`.
//!
//! Caller boundary: youtubei.js nodes arrive reduced to [`PostNode`]
//! structs (the caller reads post threads in page order, so a shared post's
//! original stays nested instead of listed separately), Autolinker is the
//! `autolink` closure, `now_ms` replaces `Date.now`, and video/playlist
//! attachments arrive already parsed by their own parsers. Localized
//! relative-time and compact-number text beyond the English forms handled
//! here stays with the caller's youtube-text helpers.

/// A thumbnail, reduced to the fields posts carry through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub url: String,
    pub width: u32,
    pub height: u32,
}

impl Thumbnail {
    pub fn new(url: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            url: url.into(),
            width,
            height,
        }
    }
}

/// One run of post text. A channel mention carries the channel ID its
/// endpoint points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostTextRun {
    pub text: String,
    pub channel_id: Option<String>,
}

impl PostTextRun {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            channel_id: None,
        }
    }

    pub fn mention(text: impl Into<String>, channel_id: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            channel_id: Some(channel_id.into()),
        }
    }
}

/// A post attachment as youtubei.js parsed it. Video and playlist
/// attachments are reduced to the identity the caller parsed them to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostAttachment {
    Image(Vec<Thumbnail>),
    Video {
        video_id: String,
    },
    Playlist {
        playlist_id: String,
    },
    MultiImage(Vec<Vec<Thumbnail>>),
    Poll {
        total_votes_text: String,
        choices: Vec<PollChoice>,
    },
    Quiz {
        total_votes_text: String,
        choices: Vec<QuizChoice>,
    },
    /// Any other attachment type, which the original logs and drops.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollChoice {
    pub text: String,
    pub image: Option<Vec<Thumbnail>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuizChoice {
    pub text: String,
    pub is_correct: bool,
    pub explanation: Option<String>,
    pub image: Option<Vec<Thumbnail>>,
}

/// A community post node: a regular backstage post, or a shared post with
/// its original nested inside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostNode {
    Backstage {
        post_id: String,
        author: String,
        author_id: String,
        author_thumbnails: Vec<Thumbnail>,
        content: Vec<PostTextRun>,
        published_text: String,
        /// `None` when YouTube hides a zero vote count.
        vote_count_text: Option<String>,
        reply_count_text: Option<String>,
        attachment: Option<PostAttachment>,
    },
    Shared {
        post_id: String,
        author: String,
        author_id: String,
        author_thumbnails: Vec<Thumbnail>,
        content: Vec<PostTextRun>,
        published_text: String,
        /// `None` when the original post was deleted.
        original_post: Option<Box<PostNode>>,
    },
}

/// A parsed community post.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPost {
    pub post_text: String,
    pub post_id: String,
    pub author_thumbnails: Vec<Thumbnail>,
    /// Milliseconds since the epoch, `None` for unparseable published text.
    pub published_time: Option<i64>,
    pub vote_count: Option<i64>,
    pub post_content: Option<ParsedPostContent>,
    pub comment_count: Option<i64>,
    pub author_id: String,
    pub author: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedPostContent {
    SharedPost(Option<Box<ParsedPost>>),
    Image(Vec<Thumbnail>),
    Video {
        video_id: String,
    },
    Playlist {
        playlist_id: String,
    },
    MultiImage(Vec<Vec<Thumbnail>>),
    Poll {
        total_votes: i64,
        choices: Vec<PollChoice>,
    },
    Quiz {
        total_votes: i64,
        choices: Vec<QuizChoice>,
    },
}

/// The channel name to show: the untranslated microformat name when
/// preferred and present, else the header's (possibly translated) name.
pub fn channel_display_name(
    header_name: &str,
    microformat_name: Option<&str>,
    prefer_original: bool,
) -> String {
    if prefer_original {
        if let Some(original) = microformat_name
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            return original.to_string();
        }
    }
    header_name.to_string()
}

/// Parses the community posts on a channel posts tab, in page order.
/// `threads` are the post threads' posts (`None` for a thread without one).
/// When the original channel name is preferred, the channel's own posts
/// carry it; posts shared from other channels keep their author name.
pub fn parse_local_community_posts(
    threads: Vec<Option<PostNode>>,
    channel_id: Option<&str>,
    microformat_name: Option<&str>,
    prefer_original: bool,
    now_ms: i64,
    autolink: impl Fn(&str) -> String,
) -> Vec<ParsedPost> {
    let mut posts: Vec<ParsedPost> = threads
        .into_iter()
        .flatten()
        .map(|post| parse_local_community_post(post, now_ms, &autolink))
        .collect();

    // Posts carry the channel's translated name, like the header.
    let original_name = if prefer_original && channel_id.is_some() {
        microformat_name
            .map(str::trim)
            .filter(|name| !name.is_empty())
    } else {
        None
    };
    if let (Some(original_name), Some(channel_id)) = (original_name, channel_id) {
        for post in &mut posts {
            if post.author_id == channel_id {
                post.author = original_name.to_string();
            }
        }
    }
    posts
}

/// Parses one community post.
pub fn parse_local_community_post(
    post: PostNode,
    now_ms: i64,
    autolink: &impl Fn(&str) -> String,
) -> ParsedPost {
    match post {
        PostNode::Shared {
            post_id,
            author,
            author_id,
            author_thumbnails,
            content,
            published_text,
            original_post,
        } => ParsedPost {
            post_text: parse_local_post_text(&content, autolink),
            post_id,
            author_thumbnails: fix_protocol_relative_thumbnails(author_thumbnails),
            published_time: calculate_published_time(&published_text, now_ms),
            // YouTube only shows likes and comments on the original post.
            vote_count: None,
            post_content: Some(ParsedPostContent::SharedPost(original_post.map(
                |original| Box::new(parse_local_community_post(*original, now_ms, autolink)),
            ))),
            comment_count: None,
            author_id,
            author,
        },
        PostNode::Backstage {
            post_id,
            author,
            author_id,
            author_thumbnails,
            content,
            published_text,
            vote_count_text,
            reply_count_text,
            attachment,
        } => ParsedPost {
            post_text: parse_local_post_text(&content, autolink),
            post_id,
            author_thumbnails: fix_protocol_relative_thumbnails(author_thumbnails),
            published_time: calculate_published_time(&published_text, now_ms),
            // YouTube hides the vote/like count on posts when it is zero.
            vote_count: Some(vote_count_text.as_deref().map_or(0, parse_subscriber_count)),
            post_content: attachment.and_then(parse_local_attachment),
            comment_count: reply_count_text.as_deref().map(parse_subscriber_count),
            author_id,
            author,
        },
    }
}

/// Post text as HTML: channel mentions link by name instead of showing the
/// channel URL (loose channel-name detection), then Autolinker runs.
pub fn parse_local_post_text(runs: &[PostTextRun], autolink: impl Fn(&str) -> String) -> String {
    if runs.iter().all(|run| run.text.is_empty()) {
        return String::new();
    }
    let mut html = String::new();
    for run in runs {
        let text = escape_html(&run.text);
        match &run.channel_id {
            Some(channel_id) => {
                let trimmed = text.trim();
                let spaces_before = &text[..text.len() - text.trim_start().len()];
                let spaces_after = &text[text.trim_end().len()..];
                html.push_str(&format!(
                    "{spaces_before}<a href=\"https://www.youtube.com/channel/{channel_id}\">{trimmed}</a>{spaces_after}"
                ));
            }
            None => html.push_str(&text),
        }
    }
    autolink(&html)
}

fn escape_html(untrusted: &str) -> String {
    untrusted
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn fix_protocol_relative_thumbnails(thumbnails: Vec<Thumbnail>) -> Vec<Thumbnail> {
    thumbnails
        .into_iter()
        .map(|mut thumbnail| {
            if thumbnail.url.starts_with("//") {
                thumbnail.url = format!("https:{}", thumbnail.url);
            }
            thumbnail
        })
        .collect()
}

fn parse_local_attachment(attachment: PostAttachment) -> Option<ParsedPostContent> {
    match attachment {
        PostAttachment::Image(image) => Some(ParsedPostContent::Image(image)),
        PostAttachment::Video { video_id } => Some(ParsedPostContent::Video { video_id }),
        PostAttachment::Playlist { playlist_id } => {
            Some(ParsedPostContent::Playlist { playlist_id })
        }
        PostAttachment::MultiImage(images) => Some(ParsedPostContent::MultiImage(images)),
        PostAttachment::Poll {
            total_votes_text,
            choices,
        } => Some(ParsedPostContent::Poll {
            total_votes: parse_subscriber_count(&total_votes_text),
            choices,
        }),
        PostAttachment::Quiz {
            total_votes_text,
            choices,
        } => Some(ParsedPostContent::Quiz {
            total_votes: parse_subscriber_count(&total_votes_text),
            choices: choices
                .into_iter()
                .map(|mut choice| {
                    choice.explanation = choice.explanation.filter(|text| !text.is_empty());
                    choice
                })
                .collect(),
        }),
        PostAttachment::Unknown => None,
    }
}

/// Relative published text (`1 month ago`, `shared 2 days ago`) to a
/// timestamp, like `calculatePublishedDate`'s English path. A month is 30
/// days; a year is 31,556,952 seconds.
pub fn calculate_published_time(published_text: &str, now_ms: i64) -> Option<i64> {
    let chars: Vec<char> = published_text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index].is_ascii_digit() {
            let start = index;
            while index < chars.len() && chars[index].is_ascii_digit() {
                index += 1;
            }
            let amount: i64 = chars[start..index]
                .iter()
                .collect::<String>()
                .parse()
                .ok()?;
            if index < chars.len() && chars[index] == ' ' {
                index += 1;
            }
            let unit_start = index;
            while index < chars.len() && chars[index].is_ascii_alphabetic() {
                index += 1;
            }
            if unit_start == index {
                return None;
            }
            let unit: String = chars[unit_start..index]
                .iter()
                .collect::<String>()
                .to_lowercase();
            let span_ms = if unit.starts_with("second") || unit == "s" {
                amount * 1_000
            } else if unit.starts_with("minute") || unit == "min" || unit == "m" {
                amount * 60_000
            } else if unit.starts_with("hour") || unit == "h" {
                amount * 3_600_000
            } else if unit.starts_with("day") || unit == "d" {
                amount * 86_400_000
            } else if unit.starts_with("week") || unit == "w" {
                amount * 604_800_000
            } else if unit.starts_with("month") || unit == "mo" {
                amount * 2_592_000_000
            } else if unit.starts_with("year") || unit == "y" {
                amount * 31_556_952_000
            } else {
                return None;
            };
            return Some(now_ms - span_ms);
        }
        index += 1;
    }
    None
}

/// A count like `511`, `60`, `1.2K` or `3M`, like
/// `parseLocalSubscriberCount`'s English path. Text without a number is 0
/// here; the original yields `NaN`, which no post field can carry.
pub fn parse_subscriber_count(text: &str) -> i64 {
    let trimmed = text.trim();
    let (number, scale) = match trimmed.chars().last() {
        Some('K' | 'k') => (&trimmed[..trimmed.len() - 1], 1_000.0),
        Some('M' | 'm') => (&trimmed[..trimmed.len() - 1], 1_000_000.0),
        Some('B' | 'b') => (&trimmed[..trimmed.len() - 1], 1_000_000_000.0),
        _ => (trimmed, 1.0),
    };
    let digits: String = number
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    // A lone separator grouping three digits groups; otherwise it decimals.
    let normalized = match digits.rsplit_once(['.', ',']) {
        Some((integer, fraction)) if fraction.len() == 3 && scale == 1.0 => {
            format!("{integer}{fraction}")
        }
        Some((integer, fraction)) => format!("{}.{}", integer.replace(['.', ','], ""), fraction),
        None => digits,
    };
    normalized
        .parse::<f64>()
        .map(|value| (value * scale).round() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHARER_ID: &str = "UCMDQxm7cUx3yXkfeHa5zJIQ";
    const ORIGINAL_AUTHOR_ID: &str = "UCMvBjCzggK1Xd5TNBxVqZwA";
    const NOW: i64 = 1_800_000_000_000;

    fn avatar(name: &str) -> Vec<Thumbnail> {
        vec![Thumbnail::new(
            format!("//yt3.googleusercontent.com/{name}=s76"),
            76,
            76,
        )]
    }

    fn backstage_post(
        post_id: &str,
        content: &str,
        attachment: Option<PostAttachment>,
    ) -> PostNode {
        PostNode::Backstage {
            post_id: post_id.to_string(),
            author: "YouTube TV".to_string(),
            author_id: ORIGINAL_AUTHOR_ID.to_string(),
            author_thumbnails: avatar("original"),
            content: vec![PostTextRun::text(content)],
            published_text: "1 month ago".to_string(),
            vote_count_text: Some("511".to_string()),
            reply_count_text: Some("60".to_string()),
            attachment,
        }
    }

    fn shared_post(post_id: &str, content: &str, original: Option<PostNode>) -> PostNode {
        PostNode::Shared {
            post_id: post_id.to_string(),
            author: "YouTube Viewers".to_string(),
            author_id: SHARER_ID.to_string(),
            author_thumbnails: avatar("sharer"),
            content: vec![PostTextRun::text(content)],
            published_text: "shared 2 days ago".to_string(),
            original_post: original.map(Box::new),
        }
    }

    fn image_attachment() -> PostAttachment {
        PostAttachment::Image(vec![Thumbnail::new(
            "https://yt3.ggpht.com/image=s640",
            640,
            360,
        )])
    }

    #[test]
    fn parses_shared_posts_in_page_order_with_their_original_post_nested() {
        let posts = parse_local_community_posts(
            vec![
                Some(backstage_post("regular-1", "A regular post", None)),
                Some(shared_post(
                    "shared-1",
                    "Check this out",
                    Some(backstage_post(
                        "original-1",
                        "NFL Sunday Ticket is back",
                        Some(image_attachment()),
                    )),
                )),
                Some(backstage_post("regular-2", "Another regular post", None)),
            ],
            Some(SHARER_ID),
            None,
            false,
            NOW,
            |text| text.to_string(),
        );

        let post_ids: Vec<&str> = posts.iter().map(|post| post.post_id.as_str()).collect();
        assert_eq!(post_ids, ["regular-1", "shared-1", "regular-2"]);

        let shared = &posts[1];
        assert_eq!(shared.post_text, "Check this out");
        assert_eq!(shared.author, "YouTube Viewers");
        assert_eq!(shared.author_id, SHARER_ID);
        assert_eq!(
            shared.author_thumbnails[0].url,
            "https://yt3.googleusercontent.com/sharer=s76"
        );
        assert!((shared.published_time.unwrap() - (NOW - 2 * 86_400_000)).abs() < 60_000);
        assert_eq!(shared.vote_count, None);
        assert_eq!(shared.comment_count, None);

        let Some(ParsedPostContent::SharedPost(Some(original))) = &shared.post_content else {
            panic!("expected a nested original post");
        };
        assert_eq!(original.post_id, "original-1");
        assert_eq!(original.post_text, "NFL Sunday Ticket is back");
        assert_eq!(original.author, "YouTube TV");
        assert_eq!(original.author_id, ORIGINAL_AUTHOR_ID);
        assert_eq!(
            original.author_thumbnails[0].url,
            "https://yt3.googleusercontent.com/original=s76"
        );
        assert_eq!(original.vote_count, Some(511));
        assert_eq!(original.comment_count, Some(60));
        let Some(ParsedPostContent::Image(image)) = &original.post_content else {
            panic!("expected an image attachment");
        };
        assert_eq!(image[0].url, "https://yt3.ggpht.com/image=s640");
    }

    #[test]
    fn keeps_shared_posts_whose_original_post_was_deleted() {
        let posts = parse_local_community_posts(
            vec![Some(shared_post("shared-1", "", None))],
            Some(SHARER_ID),
            None,
            false,
            NOW,
            |text| text.to_string(),
        );
        assert_eq!(posts[0].post_id, "shared-1");
        assert_eq!(posts[0].post_text, "");
        assert_eq!(
            posts[0].post_content,
            Some(ParsedPostContent::SharedPost(None))
        );
    }

    #[test]
    fn uses_the_untranslated_channel_name_for_the_header_and_own_posts_when_preferred() {
        let threads = || {
            vec![Some(shared_post(
                "shared-1",
                "Check this out",
                Some(backstage_post("original-1", "Original post", None)),
            ))]
        };
        let microformat_name = Some("Original Viewers ");

        assert_eq!(
            channel_display_name("YouTube Viewers", microformat_name, false),
            "YouTube Viewers"
        );
        let translated = parse_local_community_posts(
            threads(),
            Some(SHARER_ID),
            microformat_name,
            false,
            NOW,
            |text| text.to_string(),
        );
        assert_eq!(translated[0].author, "YouTube Viewers");

        assert_eq!(
            channel_display_name("YouTube Viewers", microformat_name, true),
            "Original Viewers"
        );
        let original = parse_local_community_posts(
            threads(),
            Some(SHARER_ID),
            microformat_name,
            true,
            NOW,
            |text| text.to_string(),
        );
        assert_eq!(original[0].author, "Original Viewers");
        // Posts shared from other channels keep their own author name.
        let Some(ParsedPostContent::SharedPost(Some(nested))) = &original[0].post_content else {
            panic!("expected a nested original post");
        };
        assert_eq!(nested.author, "YouTube TV");
    }

    #[test]
    fn shows_channel_mentions_by_their_name_instead_of_the_channel_url() {
        let mut post = backstage_post("mention-1", "", None);
        if let PostNode::Backstage { content, .. } = &mut post {
            *content = vec![
                PostTextRun::text("Thanks to "),
                // Mentions can name the channel instead of its handle.
                PostTextRun::mention("@Example Channel", SHARER_ID),
                PostTextRun::text("!"),
            ];
        }
        let posts = parse_local_community_posts(
            vec![Some(post)],
            Some(SHARER_ID),
            None,
            false,
            NOW,
            |text| text.to_string(),
        );
        assert_eq!(
            posts[0].post_text,
            format!("Thanks to <a href=\"https://www.youtube.com/channel/{SHARER_ID}\">@Example Channel</a>!")
        );
    }
}
