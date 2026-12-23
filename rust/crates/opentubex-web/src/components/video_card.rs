//! Video card, port of the list/grid item in
//! `src/renderer/components/FtListVideo/FtListVideo.vue` (thumbnail,
//! duration overlay, title, channel with avatar, view count,
//! published line). Menus, hover preview, SponsorBlock and DeArrow
//! stay out until their screens need them. A thumbnail URL the
//! document already carries wins over the synthesized ytimg one,
//! like the Vue card preferring the API thumbnail; the synthesized
//! `maxresdefault` falls back to `mqdefault` on error, the retry
//! `FtRetryImage` performs for videos without a max-res image.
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
    (!video_id.trim().is_empty()).then(|| {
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
    (!author_id.trim().is_empty()).then(|| {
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

/// Thumbnail the card actually loads: the document's own URL when
/// it carries one (Invidious-proxied, external media, Shorts
/// lockups), else the synthesized ytimg URL, else nothing.
pub fn card_thumbnail_url(video: &VideoItem) -> Option<String> {
    let provided = video.thumbnail_url.trim();
    if !provided.is_empty() {
        Some(provided.to_owned())
    } else if !video.video_id.trim().is_empty() {
        Some(thumbnail_url(&video.video_id, video.is_short))
    } else {
        None
    }
}

/// Inline `onerror` swapping a missing `maxresdefault` for the
/// `mqdefault` every video has, once. Only for plain YouTube IDs:
/// anything else is not interpolated into script at all.
pub fn thumbnail_fallback_onerror(video: &VideoItem) -> Option<String> {
    let plain_id = !video.video_id.is_empty()
        && video
            .video_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    (plain_id && video.thumbnail_url.trim().is_empty() && !video.is_short).then(|| {
        format!(
            "this.onerror=null;this.src='https://i.ytimg.com/vi/{}/mqdefault.jpg'",
            video.video_id
        )
    })
}

/// Published line under the title: the document's relative text
/// as-is, else the UTC ISO date of `published_ms`. Live cards hide
/// it (the Vue card shows the watching count instead); upcoming
/// premieres keep their scheduled date.
pub fn published_label(video: &VideoItem) -> Option<String> {
    if video.is_live {
        return None;
    }
    let text = video.published_text.trim();
    if !text.is_empty() {
        return Some(text.to_owned());
    }
    video
        .published_ms
        .filter(|ms| *ms > 0)
        .map(|ms| iso_date(ms.div_euclid(86_400_000)))
}

/// ISO date for a day count since 1970-01-01 (civil-from-days,
/// same algorithm as the library/home screens).
fn iso_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// First record per video ID wins, like the keyed lists these
/// feeds merge; ID-less cards are kept, they cannot collide.
pub fn dedupe_videos(videos: Vec<VideoItem>) -> Vec<VideoItem> {
    let mut seen = std::collections::HashSet::new();
    videos
        .into_iter()
        .filter(|video| video.video_id.is_empty() || seen.insert(video.video_id.clone()))
        .collect()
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
    let published = published_label(&video);
    // An empty title would leave the link without an accessible
    // name; the id is real data and identifies the target.
    let title = if video.title.trim().is_empty() {
        video.video_id.clone()
    } else {
        video.title.clone()
    };
    let author = if video.author.trim().is_empty() {
        video.author_id.clone()
    } else {
        video.author.clone()
    };
    let fallback = thumbnail_fallback_onerror(&video);
    let thumbnail = card_thumbnail_url(&video).map(|src| {
        view! {
            <img
                class="thumbnailImage"
                src=src
                alt=""
                loading="lazy"
                decoding="async"
                onerror=fallback
            />
        }
    });
    let avatar = (!video.author_thumbnail_url.trim().is_empty()).then(|| {
        view! {
            <img
                class="channelAvatar"
                src=video.author_thumbnail_url.trim().to_owned()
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
            <h3 class="h3Title" dir="auto">{title}</h3>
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
    let channel_line = (!author.trim().is_empty()).then(|| match channel {
        Some(href) => {
            view! { <a class="channelName" dir="auto" href=href>{avatar}{author}</a> }.into_any()
        }
        None => view! { <p class="channelName" dir="auto">{avatar}{author}</p> }.into_any(),
    });
    view! {
        <article>
            {head}
            <div class="info">
                {channel_line}
                {views.map(|text| view! {
                    <p class="videoInfo"><span class="viewCount">{text}</span></p>
                })}
                {published.map(|text| view! {
                    <p class="videoInfo"><span class="uploadedTime">{text}</span></p>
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
    let videos = dedupe_videos(videos);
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
    fn card_thumbnail_prefers_the_documents_own_url() {
        let mut item = video();
        assert_eq!(
            card_thumbnail_url(&item).as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg")
        );
        item.thumbnail_url = " https://example.test/thumb.jpg ".to_owned();
        assert_eq!(
            card_thumbnail_url(&item).as_deref(),
            Some("https://example.test/thumb.jpg")
        );
        // No fallback script once a provided URL is in use, and
        // never for an ID that would need escaping into script.
        assert_eq!(thumbnail_fallback_onerror(&item), None);
        item.thumbnail_url.clear();
        assert!(thumbnail_fallback_onerror(&item)
            .is_some_and(|script| script.contains("/mqdefault.jpg")));
        item.video_id = "a'b".to_owned();
        assert_eq!(thumbnail_fallback_onerror(&item), None);
        item.video_id.clear();
        assert_eq!(card_thumbnail_url(&item), None);
        item.thumbnail_url = "https://example.test/only.jpg".to_owned();
        assert_eq!(
            card_thumbnail_url(&item).as_deref(),
            Some("https://example.test/only.jpg")
        );
    }

    #[test]
    fn published_label_prefers_text_then_iso_date() {
        let mut item = video();
        assert_eq!(published_label(&item), None);
        item.published_ms = Some(1_700_000_000_000);
        assert_eq!(published_label(&item).as_deref(), Some("2023-11-14"));
        item.published_text = " 3 days ago ".to_owned();
        assert_eq!(published_label(&item).as_deref(), Some("3 days ago"));
        item.is_live = true;
        assert_eq!(published_label(&item), None);
        item.is_live = false;
        item.is_upcoming = true;
        assert_eq!(published_label(&item).as_deref(), Some("3 days ago"));
    }

    #[test]
    fn dedupe_keeps_first_and_idless_cards() {
        let mut first = video();
        first.title = "First".to_owned();
        let mut dupe = video();
        dupe.title = "Dupe".to_owned();
        let idless = VideoItem::default();
        let kept = dedupe_videos(vec![first, dupe, idless.clone(), idless]);
        let titles: Vec<&str> = kept.iter().map(|v| v.title.as_str()).collect();
        assert_eq!(titles, ["First", "", ""]);
        assert_eq!(watch_href("  "), None);
        assert_eq!(channel_href(" "), None);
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
