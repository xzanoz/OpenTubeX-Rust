//! Video card, port of the list/grid item in
//! `src/renderer/components/FtListVideo/FtListVideo.vue` (thumbnail,
//! duration overlay, title, channel, view count). Menus, hover
//! preview, SponsorBlock and DeArrow stay out until their screens
//! need them.
//!
//! The thumbnail and title are one real anchor to the hash route
//! (`#/watch/<id>`), so keyboard focus/Enter, middle-click,
//! long-press and copy-link all work without a caller callback;
//! the channel name is a second anchor to `#/channel/<id>` when an
//! author id is known. A card without a video id renders inert:
//! no focusable element that goes nowhere. `on_open`, when given,
//! still fires on click for callers that track opens, but it no
//! longer gates navigation.

use leptos::prelude::*;

use crate::data::Route;
use crate::i18n::{tr, tr_count};
use crate::model::VideoItem;

/// Hash-route href for a video, percent-encoded by [`Route`], or
/// `None` when there is no id to open.
pub fn watch_href(video_id: &str) -> Option<String> {
    (!video_id.is_empty()).then(|| {
        format!(
            "#{}",
            Route::Watch {
                id: video_id.to_owned()
            }
            .to_path()
        )
    })
}

/// Hash-route href for a channel, or `None` without an author id.
pub fn channel_href(author_id: &str) -> Option<String> {
    (!author_id.is_empty()).then(|| {
        format!(
            "#{}",
            Route::Channel {
                id: author_id.to_owned(),
                tab: None
            }
            .to_path()
        )
    })
}

/// Formats a duration like `formatDurationAsTimestamp` in
/// `src/renderer/helpers/utils.js`: `m:ss`, `h:mm:ss`, and
/// `d:hh:mm:ss` past a day, dropping leading zero units.
pub fn format_duration(length_seconds: i64) -> String {
    let total = length_seconds.max(0);
    let parts = [
        total / 86_400,
        total / 3_600 % 24,
        total / 60 % 60,
        total % 60,
    ];
    let first = if parts[0] > 0 {
        0
    } else if parts[1] > 0 {
        1
    } else {
        2
    };
    parts[first..]
        .iter()
        .enumerate()
        .map(|(index, part)| {
            if index == 0 {
                part.to_string()
            } else {
                format!("{part:02}")
            }
        })
        .collect::<Vec<_>>()
        .join(":")
}

/// Compact view count, matching the English `Intl.NumberFormat`
/// compact notation the Vue card uses (`14K`, `3.5M`, `12M`).
pub fn format_view_count(count: i64) -> String {
    let count = count.max(0);
    if count < 1_000 {
        return count.to_string();
    }
    const UNITS: [(i64, &str); 4] = [
        (1_000_000_000_000, "T"),
        (1_000_000_000, "B"),
        (1_000_000, "M"),
        (1_000, "K"),
    ];
    for (index, (divisor, suffix)) in UNITS.iter().enumerate() {
        if count >= *divisor {
            let scaled = count as f64 / *divisor as f64;
            // 999950 would round to 1000K; Intl shows 1M instead.
            if scaled >= 999.95 && index > 0 {
                let (divisor, suffix) = UNITS[index - 1];
                return format!("{}{suffix}", trim_decimal(count as f64 / divisor as f64));
            }
            return format!("{}{suffix}", trim_decimal(scaled));
        }
    }
    count.to_string()
}

fn trim_decimal(value: f64) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0").unwrap_or(&text).to_owned()
}

/// Thumbnail URL on the ytimg pattern `getVideoThumbnailUrl` builds:
/// portrait `oardefault` for Shorts, `maxresdefault` otherwise.
pub fn thumbnail_url(video_id: &str, is_short: bool) -> String {
    let quality = if is_short {
        "oardefault"
    } else {
        "maxresdefault"
    };
    format!("https://i.ytimg.com/vi/{video_id}/{quality}.jpg")
}

/// Overlay badge replacing or accompanying the duration, in the
/// priority the Vue card applies: live, then upcoming, then short.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoBadge {
    Live,
    Upcoming,
    Short,
}

impl VideoBadge {
    pub fn label(self) -> String {
        match self {
            Self::Live => tr("Video.Live Badge", "LIVE"),
            Self::Upcoming => tr("Video.Upcoming Badge", "UPCOMING"),
            Self::Short => tr("Video.Short Badge", "SHORT"),
        }
    }

    pub fn class(self) -> &'static str {
        match self {
            Self::Live => "videoDuration live",
            Self::Upcoming => "videoDuration upcoming",
            Self::Short => "videoDuration short",
        }
    }
}

pub fn video_badge(video: &VideoItem) -> Option<VideoBadge> {
    if video.is_live {
        Some(VideoBadge::Live)
    } else if video.is_upcoming {
        Some(VideoBadge::Upcoming)
    } else if video.is_short {
        Some(VideoBadge::Short)
    } else {
        None
    }
}

/// Text for the overlay on the thumbnail: the badge label for live
/// and upcoming (the Vue card swaps the duration out), the duration
/// otherwise, and nothing for a zero-length video (Vue hides `0:00`).
pub fn duration_overlay(video: &VideoItem) -> Option<(String, &'static str)> {
    match video_badge(video) {
        Some(badge @ (VideoBadge::Live | VideoBadge::Upcoming)) => {
            Some((badge.label(), badge.class()))
        }
        _ if video.length_seconds > 0 => {
            Some((format_duration(video.length_seconds), "videoDuration"))
        }
        Some(badge) => Some((badge.label(), badge.class())),
        None => None,
    }
}

/// View-count line under the title: watching count while live, view
/// count otherwise, nothing for upcoming or unknown counts.
pub fn view_count_label(video: &VideoItem) -> Option<String> {
    let raw = video.view_count?;
    let count = format_view_count(raw);
    if video.is_live {
        Some(tr_count(
            "Global.Counts.Watching Count",
            "{count} watching",
            raw,
            &count,
        ))
    } else if video.is_upcoming {
        None
    } else {
        Some(tr_count(
            "Global.Counts.View Count",
            "{count} views",
            raw,
            &count,
        ))
    }
}

#[component]
pub fn VideoCard(
    video: VideoItem,
    #[prop(optional)] on_open: Option<Callback<String>>,
) -> impl IntoView {
    let href = watch_href(&video.video_id);
    let channel = channel_href(&video.author_id);
    let overlay = duration_overlay(&video);
    let views = view_count_label(&video);
    // An empty title would leave the link without an accessible
    // name; the id is real data and identifies the target.
    let title = if video.title.is_empty() {
        video.video_id.clone()
    } else {
        video.title.clone()
    };
    let author = if video.author.is_empty() {
        video.author_id.clone()
    } else {
        video.author.clone()
    };
    let thumbnail = (!video.video_id.is_empty()).then(|| {
        view! {
            <img
                class="thumbnailImage"
                src=thumbnail_url(&video.video_id, video.is_short)
                alt=""
                loading="lazy"
                decoding="async"
            />
        }
    });
    let head = view! {
        <div class="videoThumbnail">
            {thumbnail}
            {overlay.map(|(text, class)| view! {
                <div class=class>{text}</div>
            })}
        </div>
        <div class="info">
            <h3 class="h3Title">{title}</h3>
        </div>
    };
    let head = match href {
        Some(href) => {
            let video_id = video.video_id.clone();
            view! {
                <a
                    class="ft-list-video ft-list-item"
                    href=href
                    on:click=move |_| {
                        if let Some(on_open) = on_open {
                            on_open.run(video_id.clone());
                        }
                    }
                >
                    {head}
                </a>
            }
            .into_any()
        }
        None => view! { <div class="ft-list-video ft-list-item">{head}</div> }.into_any(),
    };
    let channel_line = (!author.is_empty()).then(|| match channel {
        Some(href) => view! { <a class="channelName" href=href>{author}</a> }.into_any(),
        None => view! { <p class="channelName">{author}</p> }.into_any(),
    });
    view! {
        <article>
            {head}
            <div class="info">
                {channel_line}
                {views.map(|text| view! {
                    <p class="videoInfo"><span class="viewCount">{text}</span></p>
                })}
            </div>
        </article>
    }
}

#[component]
pub fn VideoList(
    videos: Vec<VideoItem>,
    #[prop(optional)] on_open: Option<Callback<String>>,
) -> impl IntoView {
    let cards = match on_open {
        Some(on_open) => videos
            .into_iter()
            .map(|video| view! { <VideoCard video=video on_open=on_open/> })
            .collect_view()
            .into_any(),
        None => videos
            .into_iter()
            .map(|video| view! { <VideoCard video=video/> })
            .collect_view()
            .into_any(),
    };
    view! { <div class="video-list">{cards}</div> }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video() -> VideoItem {
        VideoItem {
            video_id: "dQw4w9WgXcQ".to_owned(),
            title: "Title".to_owned(),
            author: "Channel".to_owned(),
            length_seconds: 754,
            view_count: Some(14_000),
            ..Default::default()
        }
    }

    #[test]
    fn formats_durations_like_the_vue_helper() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(59), "0:59");
        assert_eq!(format_duration(60), "1:00");
        assert_eq!(format_duration(754), "12:34");
        assert_eq!(format_duration(3_723), "1:02:03");
        assert_eq!(format_duration(90_061), "1:01:01:01");
        assert_eq!(format_duration(-5), "0:00");
    }

    #[test]
    fn formats_compact_view_counts() {
        assert_eq!(format_view_count(0), "0");
        assert_eq!(format_view_count(999), "999");
        assert_eq!(format_view_count(1_000), "1K");
        assert_eq!(format_view_count(1_400), "1.4K");
        assert_eq!(format_view_count(14_000), "14K");
        assert_eq!(format_view_count(143_000), "143K");
        assert_eq!(format_view_count(3_500_000), "3.5M");
        assert_eq!(format_view_count(12_000_000), "12M");
        assert_eq!(format_view_count(1_200_000_000), "1.2B");
        // Rounds up into the next unit instead of showing 1000K.
        assert_eq!(format_view_count(999_950), "1M");
    }

    #[test]
    fn hrefs_are_real_hash_routes_and_empty_ids_have_none() {
        assert_eq!(
            watch_href("dQw4w9WgXcQ").as_deref(),
            Some("#/watch/dQw4w9WgXcQ")
        );
        assert_eq!(channel_href("UCabc").as_deref(), Some("#/channel/UCabc"));
        // Ids from storage/API documents are not trusted to be
        // route-safe; a slash or hash must not forge extra segments.
        assert_eq!(
            watch_href("a/b#c d").as_deref(),
            Some("#/watch/a%2Fb%23c%20d")
        );
        assert_eq!(watch_href(""), None);
        assert_eq!(channel_href(""), None);
    }

    #[test]
    fn builds_ytimg_thumbnail_urls() {
        assert_eq!(
            thumbnail_url("dQw4w9WgXcQ", false),
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg"
        );
        assert_eq!(
            thumbnail_url("dQw4w9WgXcQ", true),
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/oardefault.jpg"
        );
    }

    #[test]
    fn badge_priority_is_live_upcoming_short() {
        let mut item = video();
        assert_eq!(video_badge(&item), None);
        item.is_short = true;
        assert_eq!(video_badge(&item), Some(VideoBadge::Short));
        item.is_upcoming = true;
        assert_eq!(video_badge(&item), Some(VideoBadge::Upcoming));
        item.is_live = true;
        assert_eq!(video_badge(&item), Some(VideoBadge::Live));
    }

    #[test]
    fn overlay_swaps_duration_for_live_and_upcoming() {
        let mut item = video();
        assert_eq!(
            duration_overlay(&item),
            Some(("12:34".to_owned(), "videoDuration"))
        );
        item.is_live = true;
        assert_eq!(
            duration_overlay(&item),
            Some(("LIVE".to_owned(), "videoDuration live"))
        );
        item.is_live = false;
        item.is_upcoming = true;
        assert_eq!(
            duration_overlay(&item),
            Some(("UPCOMING".to_owned(), "videoDuration upcoming"))
        );
        item.is_upcoming = false;
        item.length_seconds = 0;
        assert_eq!(duration_overlay(&item), None);
        item.is_short = true;
        assert_eq!(
            duration_overlay(&item),
            Some(("SHORT".to_owned(), "videoDuration short"))
        );
    }

    #[test]
    fn view_count_label_follows_live_state() {
        let mut item = video();
        assert_eq!(view_count_label(&item).as_deref(), Some("14K views"));
        item.is_live = true;
        assert_eq!(view_count_label(&item).as_deref(), Some("14K watching"));
        item.is_live = false;
        item.is_upcoming = true;
        assert_eq!(view_count_label(&item), None);
        item.is_upcoming = false;
        item.view_count = None;
        assert_eq!(view_count_label(&item), None);
    }
}
