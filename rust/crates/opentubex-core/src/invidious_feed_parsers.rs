//! Invidious feed parsers, ported from
//! `src/renderer/helpers/api/invidious-feed-parsers.js`, with the
//! English relative-date part of `calculatePublishedDate` from
//! `feed-metadata.js` inlined (the localized
//! `parseRelativeTimeSpan` stays with the caller, which passes the
//! clock in).
//! The unit tests below mirror the feed-parser cases in
//! `tests/unit/invidious-feed-parsers.test.mjs`; the subscription
//! entry reconciliation that test also exercises is a separate module.

/// One video of an Invidious channel response, the fields the parsers
/// read or write. Timestamps are seconds until
/// [`set_published_timestamp`] turns `published` into milliseconds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InvidiousVideo {
    pub video_id: String,
    pub author_id: Option<String>,
    pub is_upcoming: bool,
    pub live_now: bool,
    pub is_short: bool,
    pub is_premiere: bool,
    pub published: Option<f64>,
    pub premiere_timestamp: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Thumbnail {
    pub url: Option<String>,
}

/// A community post attachment as the parser returns it.
#[derive(Debug, Clone, PartialEq)]
pub enum CommunityAttachment {
    /// Only seen when a video was made private; not supported on the local API.
    Error {
        message: Option<String>,
    },
    Image {
        thumbnails: Vec<Thumbnail>,
    },
    Video {
        thumbnails: Option<Vec<Thumbnail>>,
    },
    MultiImage {
        images: Vec<Vec<Thumbnail>>,
    },
    Poll {
        total_votes: i64,
        choices: Vec<PollChoice>,
    },
    Quiz {
        total_votes: i64,
        choices: Vec<QuizChoice>,
    },
    Playlist,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PollChoice {
    pub text: String,
    pub image: Option<Vec<Thumbnail>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuizChoice {
    pub text: String,
    pub is_correct: bool,
    pub image: Option<Vec<Thumbnail>>,
}

/// One raw community post of an Invidious response.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommunityPostInput {
    pub content_html: String,
    pub comment_id: String,
    pub author_thumbnails: Vec<Thumbnail>,
    pub published_text: String,
    pub like_count: Option<i64>,
    pub attachment: Option<CommunityAttachmentInput>,
    pub reply_count: Option<i64>,
    pub author_id: Option<String>,
    pub author: Option<String>,
}

/// The raw attachment; `kind` is the response's `type`, and an
/// unknown kind parses to `None` after the original's `console.error`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommunityAttachmentInput {
    pub error: Option<String>,
    pub kind: String,
    pub image_thumbnails: Vec<Thumbnail>,
    pub video_thumbnails: Option<Vec<Thumbnail>>,
    pub images: Vec<Vec<Thumbnail>>,
    pub total_votes: Option<i64>,
    pub poll_choices: Vec<PollChoice>,
    pub quiz_choices: Vec<QuizChoice>,
}

/// One parsed community post.
#[derive(Debug, Clone, PartialEq)]
pub struct CommunityPost {
    pub post_text: String,
    pub post_id: String,
    pub author_thumbnails: Vec<Thumbnail>,
    pub published_time: Option<i64>,
    pub vote_count: Option<i64>,
    pub post_content: Option<CommunityAttachment>,
    pub comment_count: Option<i64>,
    pub author_id: Option<String>,
    pub author: Option<String>,
}

/// The parsers bound to one instance, as `createInvidiousFeedParsers`
/// binds them. `proxy_images` is false for Yattee servers, which do
/// not proxy YouTube's images.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvidiousFeedParsers {
    pub instance_url: String,
    pub proxy_images: bool,
}

impl InvidiousFeedParsers {
    pub fn new(instance_url: impl Into<String>) -> Self {
        Self {
            instance_url: instance_url.into(),
            proxy_images: true,
        }
    }

    pub fn get_current_instance_url(&self) -> &str {
        &self.instance_url
    }

    /// Rewrite a YouTube image URL to the instance's image proxy.
    pub fn youtube_image_url_to_invidious(
        &self,
        url: Option<&str>,
        current_instance: Option<&str>,
    ) -> Option<String> {
        let url = url?;
        // Can be prefixed with `https://` or `//` (protocol relative).
        let url = match url.strip_prefix("//") {
            Some(rest) => format!("https://{rest}"),
            None => url.to_owned(),
        };
        let current_instance = match current_instance {
            Some(instance) => instance,
            None => {
                if !self.proxy_images {
                    return Some(url);
                }
                &self.instance_url
            }
        };
        for host in [
            "yt3.ggpht.com",
            "yt4.ggpht.com",
            "yt3.googleusercontent.com",
        ] {
            if let Some(rest) = url
                .strip_prefix("https://")
                .and_then(|rest| rest.strip_prefix(host))
            {
                if rest.is_empty() || rest.starts_with(['/', '?', '#']) {
                    return Some(format!("{current_instance}/ggpht{rest}"));
                }
            }
        }
        // i.ytimg.com, i1.ytimg.com, ... (`i\d*\.ytimg\.com`)
        if let Some(rest) = url.strip_prefix("https://i") {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if let Some(rest) = rest[digits..].strip_prefix(".ytimg.com") {
                if rest.is_empty() || rest.starts_with(['/', '?', '#']) {
                    return Some(format!("{current_instance}/ggpht{rest}"));
                }
            }
        }
        Some(url)
    }

    fn proxy_thumbnails(&self, thumbnails: Vec<Thumbnail>) -> Vec<Thumbnail> {
        thumbnails
            .into_iter()
            .map(|thumbnail| Thumbnail {
                url: self.youtube_image_url_to_invidious(thumbnail.url.as_deref(), None),
            })
            .collect()
    }

    fn proxy_optional_thumbnails(
        &self,
        thumbnails: Option<Vec<Thumbnail>>,
    ) -> Option<Vec<Thumbnail>> {
        thumbnails.map(|thumbnails| self.proxy_thumbnails(thumbnails))
    }

    pub fn parse_invidious_community_data(
        &self,
        data: CommunityPostInput,
        now_ms: i64,
    ) -> CommunityPost {
        CommunityPost {
            // Use #/ to support channel YT links.
            post_text: data.content_html.replace("href=\"/", "href=\"#/"),
            post_id: data.comment_id,
            author_thumbnails: self.proxy_thumbnails(data.author_thumbnails),
            published_time: calculate_published_date(&data.published_text, now_ms),
            vote_count: data.like_count,
            post_content: self.parse_invidious_community_attachments(data.attachment),
            comment_count: data.reply_count,
            author_id: data.author_id,
            author: data.author,
        }
    }

    fn parse_invidious_community_attachments(
        &self,
        data: Option<CommunityAttachmentInput>,
    ) -> Option<CommunityAttachment> {
        let data = data?;
        if let Some(message) = data.error {
            return Some(CommunityAttachment::Error {
                message: Some(message),
            });
        }
        match data.kind.as_str() {
            "image" => Some(CommunityAttachment::Image {
                thumbnails: self.proxy_thumbnails(data.image_thumbnails),
            }),
            "video" => Some(CommunityAttachment::Video {
                thumbnails: self.proxy_optional_thumbnails(data.video_thumbnails),
            }),
            "multiImage" => Some(CommunityAttachment::MultiImage {
                images: data
                    .images
                    .into_iter()
                    .map(|thumbnails| self.proxy_thumbnails(thumbnails))
                    .collect(),
            }),
            // https://github.com/iv-org/invidious/pull/3635/files
            "poll" => Some(CommunityAttachment::Poll {
                total_votes: data.total_votes.unwrap_or(0),
                choices: data
                    .poll_choices
                    .into_iter()
                    .map(|choice| PollChoice {
                        text: choice.text,
                        image: self.proxy_optional_thumbnails(choice.image),
                    })
                    .collect(),
            }),
            "quiz" => Some(CommunityAttachment::Quiz {
                total_votes: data.total_votes.unwrap_or(0),
                choices: data
                    .quiz_choices
                    .into_iter()
                    .map(|choice| QuizChoice {
                        text: choice.text,
                        is_correct: choice.is_correct,
                        image: self.proxy_optional_thumbnails(choice.image),
                    })
                    .collect(),
            }),
            "playlist" => Some(CommunityAttachment::Playlist),
            _ => None,
        }
    }

    /// Normalize a raw Invidious channel response's videos, as an
    /// Android worker fetches it. Shorts are never upcoming and carry
    /// no publication time; the rest get their author and timestamps
    /// normalized. `now_ms` is the clock `setPublishedTimestamp` reads
    /// for live videos.
    pub fn normalize_invidious_subscription_videos(
        &self,
        feed_type: &str,
        mut videos: Vec<InvidiousVideo>,
        channel_id: &str,
        now_ms: i64,
    ) -> Vec<InvidiousVideo> {
        if feed_type == "shorts" {
            for video in &mut videos {
                video.is_upcoming = false;
                video.is_short = true;
                video.published = None;
                video.premiere_timestamp = None;
            }
        } else {
            normalize_many_invidious_videos_attributes(&mut videos, Some(channel_id));
            set_multiple_published_timestamps(&mut videos, now_ms);
        }
        videos
    }

    /// The posts half of `normalizeInvidiousSubscriptionFeed`.
    pub fn normalize_invidious_subscription_posts(
        &self,
        comments: Option<Vec<CommunityPostInput>>,
        now_ms: i64,
    ) -> Vec<CommunityPost> {
        comments
            .unwrap_or_default()
            .into_iter()
            .map(|post| self.parse_invidious_community_data(post, now_ms))
            .collect()
    }
}

pub fn normalize_many_invidious_videos_attributes(
    videos: &mut [InvidiousVideo],
    fallback_author_id: Option<&str>,
) {
    let fallback_author_id = fallback_author_id.filter(|id| !id.is_empty());
    for video in videos {
        normalize_one_invidious_video_attributes(video, fallback_author_id);
    }
}

pub fn normalize_one_invidious_video_attributes(
    video: &mut InvidiousVideo,
    fallback_author_id: Option<&str>,
) {
    if video.author_id.as_deref() == Some("") {
        video.author_id = fallback_author_id.map(str::to_owned);
    }
    video.is_premiere = video.live_now && video.premiere_timestamp.is_some_and(|time| time > 0.0);
}

pub fn set_multiple_published_timestamps(videos: &mut [InvidiousVideo], now_ms: i64) {
    for video in videos {
        set_published_timestamp(video, now_ms);
    }
}

pub fn set_published_timestamp(video: &mut InvidiousVideo, now_ms: i64) {
    if video.live_now {
        video.published = Some(now_ms as f64);
    } else if video.is_upcoming {
        // Invidious reports the time it parsed the page for upcoming entries, not
        // their announcement, so the subscription feed tracks first-seen time.
        video.published = video.premiere_timestamp.map(|time| time * 1000.0);
    } else if let Some(published) = video.published {
        video.published = Some(published * 1000.0);
    }
}

/// `calculatePublishedDate` for English relative text such as
/// "3 days ago": the first number and unit in the text.
pub fn calculate_published_date(published_text: &str, now_ms: i64) -> Option<i64> {
    if published_text.is_empty() {
        return None;
    }
    let bytes = published_text.as_bytes();
    let start = bytes.iter().position(u8::is_ascii_digit)?;
    let amount_end = start
        + bytes[start..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
    let amount: i64 = published_text[start..amount_end].parse().ok()?;
    let rest = published_text[amount_end..]
        .strip_prefix(' ')
        .unwrap_or(&published_text[amount_end..]);
    let unit_end = rest
        .bytes()
        .take_while(|byte| byte.is_ascii_alphabetic())
        .count();
    if unit_end == 0 {
        return None;
    }
    let time_frame = rest[..unit_end].to_ascii_lowercase();
    let time_span = if time_frame.starts_with("second") || time_frame == "s" {
        amount * 1_000
    } else if time_frame.starts_with("minute") || time_frame == "min" || time_frame == "m" {
        amount * 60_000
    } else if time_frame.starts_with("hour") || time_frame == "h" {
        amount * 3_600_000
    } else if time_frame.starts_with("day") || time_frame == "d" {
        amount * 86_400_000
    } else if time_frame.starts_with("week") || time_frame == "w" {
        amount * 604_800_000
    } else if time_frame.starts_with("month") || time_frame == "mo" {
        // 30 day month being used.
        amount * 2_592_000_000
    } else if time_frame.starts_with("year") || time_frame == "y" {
        amount * 31_556_952_000
    } else {
        return None;
    };
    Some(now_ms - time_span)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600_000;
    const DAY: i64 = 24 * HOUR;
    const CHANNEL_ID: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";

    fn parsers() -> InvidiousFeedParsers {
        InvidiousFeedParsers::new("https://invidious.example")
    }

    // Mirrors tests/unit/invidious-feed-parsers.test.mjs.
    #[test]
    fn preserves_unknown_post_comment_counts_without_losing_known_zero_and_one() {
        let posts = parsers().normalize_invidious_subscription_posts(
            Some(
                [None, None, Some(0), Some(1)]
                    .into_iter()
                    .enumerate()
                    .map(|(index, reply_count)| CommunityPostInput {
                        comment_id: format!("post-{index}"),
                        content_html: "A community update".to_owned(),
                        published_text: "1 day ago".to_owned(),
                        reply_count,
                        ..Default::default()
                    })
                    .collect(),
            ),
            0,
        );
        let comment_counts: Vec<Option<i64>> =
            posts.iter().map(|post| post.comment_count).collect();
        assert_eq!(comment_counts, [None, None, Some(0), Some(1)]);
    }

    #[test]
    fn keeps_an_upcoming_entry_at_its_scheduled_time_across_refreshes() {
        // A channel's first fetch has no previous fetch time and falls
        // back to the clock; the scheduled premiere is 90 days out.
        let first_fetch = 1_700_000_000_000_i64;
        let scheduled_time = first_fetch + 90 * DAY;
        let fetch_channel = |fetch_time: i64, new_videos: Vec<InvidiousVideo>| {
            let mut videos = new_videos;
            videos.push(InvidiousVideo {
                video_id: "upcoming".to_owned(),
                author_id: Some(CHANNEL_ID.to_owned()),
                is_upcoming: true,
                live_now: false,
                published: Some((fetch_time / 1000) as f64),
                premiere_timestamp: Some((scheduled_time / 1000) as f64),
                ..Default::default()
            });
            videos.push(InvidiousVideo {
                video_id: "older".to_owned(),
                author_id: Some(CHANNEL_ID.to_owned()),
                is_upcoming: false,
                live_now: false,
                published: Some(((first_fetch - 5 * DAY) / 1000) as f64),
                premiere_timestamp: Some(0.0),
                ..Default::default()
            });
            parsers()
                .normalize_invidious_subscription_videos("videos", videos, CHANNEL_ID, fetch_time)
        };

        // The parser half of the original: every refresh reports the
        // upcoming entry at its premiere time, not the fetch time, so
        // the subscription reconciliation can keep its first-seen place.
        for days in [0, 1, 2, 7] {
            let fetch_time = first_fetch + days * DAY;
            let uploaded = InvidiousVideo {
                video_id: format!("uploaded-{days}"),
                author_id: Some(CHANNEL_ID.to_owned()),
                published: Some(((fetch_time - 2 * HOUR) / 1000) as f64),
                premiere_timestamp: Some(0.0),
                ..Default::default()
            };
            let videos = fetch_channel(fetch_time, vec![uploaded]);
            let upcoming = videos
                .iter()
                .find(|video| video.video_id == "upcoming")
                .expect("upcoming");
            assert_eq!(upcoming.published, Some(scheduled_time as f64));
            let older = videos
                .iter()
                .find(|video| video.video_id == "older")
                .expect("older");
            assert_eq!(older.published, Some((first_fetch - 5 * DAY) as f64));
        }
    }
}
