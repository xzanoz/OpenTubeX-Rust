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

use crate::data::{external_platform, ExternalItem, ExternalTarget, Route};
use crate::i18n::{tr, tr_count};
use crate::model::VideoItem;

/// Hash-route href for a video, percent-encoded by [`Route`], or
/// `None` when there is no id to open.
pub fn watch_href(video_id: &str) -> Option<String> {
    let video_id = video_id.trim();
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
    let author_id = author_id.trim();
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
/// The id is one path segment, never raw interpolation: everything
/// outside the YouTube id alphabet (`A-Za-z0-9-_`) is
/// percent-encoded, dots included, so `../`, `?`, `#`, `%`, spaces
/// or quotes in a stored/API id cannot traverse the path or forge
/// a query/fragment. A plain id passes through unchanged.
pub fn thumbnail_url(video_id: &str, is_short: bool) -> String {
    let quality = if is_short {
        "oardefault"
    } else {
        "maxresdefault"
    };
    let mut segment = String::with_capacity(video_id.len());
    for byte in video_id.trim().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' => segment.push(byte as char),
            _ => segment.push_str(&format!("%{byte:02X}")),
        }
    }
    format!("https://i.ytimg.com/vi/{segment}/{quality}.jpg")
}

/// An image URL from a document, safe to put in `src`, or `None`:
/// http(s), protocol-relative and relative URLs, plus inline
/// `data:image/`. Other schemes (`javascript:`, `file:`, `blob:`),
/// credentialed authorities, and raw whitespace/control/backslash
/// (which browsers reinterpret, e.g. `\` as `/`) are rejected
/// instead of silently loading a broken or smuggled address.
fn image_src(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty()
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("data:image/") {
        return Some(url.to_owned());
    }
    let authority = ["https://", "http://", "//"]
        .iter()
        .find_map(|prefix| lower.strip_prefix(prefix).map(|_| &url[prefix.len()..]))
        .map(|rest| rest.split(['/', '?', '#']).next().unwrap_or_default());
    match authority {
        // Absolute or protocol-relative: needs a real,
        // credential-free authority, like `external_media_href`.
        Some(authority) => {
            (!authority.is_empty() && !authority.contains('@')).then(|| url.to_owned())
        }
        // Relative unless it carries some other scheme: a colon
        // before any `/`, `?` or `#` is a scheme, not a path.
        None => {
            let scheme_end = url.find(':');
            let path_end = url.find(['/', '?', '#']);
            match (scheme_end, path_end) {
                (Some(colon), Some(end)) if colon > end => Some(url.to_owned()),
                (None, _) => Some(url.to_owned()),
                _ => None,
            }
        }
    }
}

/// Thumbnail the card actually loads: the document's own URL when
/// it carries a usable one (Invidious-proxied, external media,
/// Shorts lockups), else the synthesized ytimg URL, else nothing.
pub fn card_thumbnail_url(video: &VideoItem) -> Option<String> {
    if let Some(provided) = image_src(&video.thumbnail_url) {
        Some(provided)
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
    let video_id = video.video_id.trim();
    let plain_id = !video_id.is_empty()
        && video_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    // Only when the card loads the synthesized URL: a usable
    // provided thumbnail has no ytimg fallback to swap in.
    (plain_id && image_src(&video.thumbnail_url).is_none() && !video.is_short).then(|| {
        format!("this.onerror=null;this.src='https://i.ytimg.com/vi/{video_id}/mqdefault.jpg'")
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
    // A negative count is an unknown sentinel, not zero views.
    let raw = video.view_count.filter(|count| *count >= 0)?;
    let count = format_view_count(raw);
    if video.is_live && raw <= 0 {
        // Instance did not report a watching count.
        None
    } else if video.is_live {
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

/// Channel avatar: the real image when the document carries
/// one, else an initial disc so the channel line never shows
/// an empty grey circle.
fn channel_avatar(url: &str, author: &str) -> impl IntoView {
    let url = image_src(url).unwrap_or_default();
    if url.is_empty() {
        let initial = author
            .trim()
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".to_owned());
        view! { <span class="channelAvatar channelAvatarInitial" aria-hidden="true">{initial}</span> }
            .into_any()
    } else {
        view! {
            <img
                class="channelAvatar"
                src=url
                alt=""
                loading="lazy"
                decoding="async"
            />
        }
        .into_any()
    }
}

/// Views and published time on one muted line ("8.3M views ·
/// 17 hours ago"), either part alone when the other is unknown.
fn meta_line(views: Option<String>, published: Option<String>) -> Option<String> {
    match (views, published) {
        (Some(views), Some(published)) => Some(format!("{views} \u{b7} {published}")),
        (Some(views), None) => Some(views),
        (None, Some(published)) => Some(published),
        (None, None) => None,
    }
}

/// Quick bookmark badge inputs (Eve wiring, core truth): the badge
/// only marks a video already saved in the quick bookmark
/// playlist, on phone/TV card layouts where the thumbnail button
/// moved into the menu. It is a `role="img"` marker labelled with
/// the playlist name, not a toggle button; toggling stays in the
/// menu. Caller passes `saved` from its playlist lookup.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuickBookmarkBadgeProp {
    pub saved: bool,
    pub phone_layout: bool,
    pub tv_layout: bool,
    /// Quick bookmark enabled (playlists shown, playlist exists).
    pub enabled: bool,
    /// False inside the quick bookmark playlist itself.
    pub button_enabled: bool,
    /// Stored playlist icon: built-in name, emoji, or image URL.
    pub icon: String,
    pub playlist_name: String,
}

fn quick_bookmark_badge_view(prop: &QuickBookmarkBadgeProp) -> Option<impl IntoView> {
    use opentubex_core::quick_bookmark_badge::{
        quick_bookmark_badge, QuickBookmarkBadgeIcon, QuickBookmarkBadgeSurface,
    };
    use opentubex_core::quick_bookmark_icons::QuickBookmarkIconInput;
    let badge = quick_bookmark_badge(
        QuickBookmarkBadgeSurface::Card {
            capacitor: false,
            phone_layout: prop.phone_layout,
            tv_layout: prop.tv_layout,
            enabled: prop.enabled,
            button_enabled: prop.button_enabled,
        },
        prop.saved,
        false,
        QuickBookmarkIconInput::Named(&prop.icon),
        &prop.playlist_name,
    )?;
    let label = badge.label.to_owned();
    let inner = match badge.icon {
        QuickBookmarkBadgeIcon::Glyph(_, name) => {
            let path = match name {
                "clock-filled" => "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Zm1 5h-2v6l5 3 1-1.7-4-2.3Z",
                "heart-filled" => "M12 21s-7.5-4.7-10-9C.4 8.9 2.3 5 5.7 5c2 0 3.4 1.1 4.3 2.4h4C15 6.1 16.4 5 18.3 5c3.4 0 5.3 3.9 3.7 7-2.5 4.3-10 9-10 9Z",
                "list-filled" => "M4 6h16v2H4Zm0 5h16v2H4Zm0 5h10v2H4Z",
                "play-filled" => "M7 4l13 8-13 8Z",
                "film-filled" => "M4 3h16a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1Zm3 2v4h2V5Zm10 0v4h2V5ZM7 11v2h2v-2Zm10 0v2h2v-2ZM7 15v4h2v-4Zm10 0v4h2v-4Z",
                _ => "M6 3h12a1 1 0 0 1 1 1v17l-7-4.5L5 21V4a1 1 0 0 1 1-1Z",
            };
            view! {
                <svg aria-hidden="true" focusable="false" width="16" height="16" viewBox="0 0 24 24">
                    <path d=path fill="currentColor" />
                </svg>
            }
            .into_any()
        }
        QuickBookmarkBadgeIcon::Emoji { value, checked } => {
            let value = value.to_owned();
            view! {
                <span aria-hidden="true">{value}</span>
                {checked.then(|| view! { <span class="quick-bookmark-check" aria-hidden="true">"\u{2713}"</span> })}
            }
            .into_any()
        }
        QuickBookmarkBadgeIcon::Image { value, checked } => {
            let src = image_src(value).unwrap_or_default();
            view! {
                <img class="quick-bookmark-image" src=src alt="" loading="lazy" decoding="async" />
                {checked.then(|| view! { <span class="quick-bookmark-check" aria-hidden="true">"\u{2713}"</span> })}
            }
            .into_any()
        }
    };
    Some(view! {
        <span class="quick-bookmark-badge" role="img" title=label.clone() aria-label=label>
            {inner}
        </span>
    })
}

#[component]
pub fn VideoCard(
    video: VideoItem,
    #[prop(optional)] on_open: Option<Callback<String>>,
    #[prop(optional)] quick_bookmark: Option<QuickBookmarkBadgeProp>,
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
    let avatar = channel_avatar(&video.author_thumbnail_url, &author);
    let head = view! {
        <div class="videoThumbnail">
            {thumbnail}
            {quick_bookmark.as_ref().and_then(quick_bookmark_badge_view)}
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
            view! { <a class="channelName" dir="auto" href=href>{avatar}<span>{author}</span></a> }
                .into_any()
        }
        None => view! {
            <p class="channelName" dir="auto">{avatar}<span>{author}</span></p>
        }
        .into_any(),
    });
    view! {
        <article>
            {head}
            <div class="info">
                {channel_line}
                {meta_line(views, published).map(|text| view! {
                    <p class="videoInfo card-meta">{text}</p>
                })}
            </div>
        </article>
    }
}

/// Hash-route href that plays an external item
/// (`#/external-media?url=...`, the route `FtListFeedItem.vue`
/// links to), or `None` for an address the route parser would
/// reject anyway: not http(s), credentialed, or hostless. The
/// item model already validates, but its fields are public, so
/// the card does not trust them into an anchor unchecked.
pub fn external_media_href(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty()
        || authority.contains('@')
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return None;
    }
    Some(format!(
        "#{}",
        Route::External(ExternalTarget::Media {
            url: url.to_owned(),
            timestamp_ms: None,
        })
        .to_path()
    ))
}

/// Hash-route href for an external channel page, or `None`
/// without a known platform and a channel id: the route parser
/// rejects unknown platforms, so linking one would go nowhere.
pub fn external_channel_href(platform: &str, channel_id: &str) -> Option<String> {
    let (platform, channel_id) = (platform.trim(), channel_id.trim());
    (external_platform(platform).is_some() && !channel_id.is_empty()).then(|| {
        format!(
            "#{}",
            Route::External(ExternalTarget::Channel {
                platform: platform.to_owned(),
                id: channel_id.to_owned(),
                tab: None,
            })
            .to_path()
        )
    })
}

/// Hash-route href for an external category page (the game/topic
/// a live stream belongs to), same gating as the channel href.
pub fn external_category_href(platform: &str, category_id: &str) -> Option<String> {
    let (platform, category_id) = (platform.trim(), category_id.trim());
    (external_platform(platform).is_some() && !category_id.is_empty()).then(|| {
        format!(
            "#{}",
            Route::External(ExternalTarget::Category {
                platform: platform.to_owned(),
                id: category_id.to_owned(),
                tab: None,
            })
            .to_path()
        )
    })
}

/// Platform badge text: the display name for a known platform,
/// the raw id for one this build does not know yet (it still
/// names its source), nothing without a platform. This is the
/// text form of the platform icon `FtListFeedItem.vue` puts on
/// the channel line with the platform name as its title.
pub fn platform_badge_label(platform: &str) -> Option<String> {
    let platform = platform.trim();
    (!platform.is_empty()).then(|| {
        external_platform(platform)
            .map_or(platform, |meta| meta.name)
            .to_owned()
    })
}

/// Published line for an external item, like [`published_label`]:
/// live cards hide it (the watching count speaks instead), the
/// rest show the UTC ISO date of `published_ms`. The model
/// carries no relative text, so there is nothing to prefer.
pub fn external_published_label(item: &ExternalItem) -> Option<String> {
    if item.is_live {
        return None;
    }
    item.published_ms
        .filter(|ms| *ms > 0)
        .map(|ms| iso_date(ms.div_euclid(86_400_000)))
}

/// Thumbnail overlay for an external item, like
/// [`duration_overlay`]: live/upcoming badge swaps the duration
/// out, a sub-second or unknown duration shows nothing.
pub fn external_duration_overlay(item: &ExternalItem) -> Option<(String, &'static str)> {
    if item.is_live {
        let badge = VideoBadge::Live;
        Some((badge.label(), badge.class()))
    } else if item.is_upcoming {
        let badge = VideoBadge::Upcoming;
        Some((badge.label(), badge.class()))
    } else {
        item.duration_seconds
            .filter(|seconds| seconds.is_finite() && *seconds >= 1.0)
            .map(|seconds| (format_duration(seconds as i64), "videoDuration"))
    }
}

/// View-count line for an external item, like
/// [`view_count_label`]: watching while live, nothing upcoming
/// or unknown.
pub fn external_view_count_label(item: &ExternalItem) -> Option<String> {
    let raw = item
        .view_count
        .filter(|count| count.is_finite() && *count >= 0.0)? as i64;
    let count = format_view_count(raw);
    if item.is_live && raw <= 0 {
        None
    } else if item.is_live {
        Some(tr_count(
            "Global.Counts.Watching Count",
            "{count} watching",
            raw,
            &count,
        ))
    } else if item.is_upcoming {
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

/// One external-platform item as a card, the single counterpart
/// of [`VideoCard`] for `FtListFeedItem.vue` items: same
/// thumbnail/title anchor, channel line with avatar, view and
/// published lines, and lazy images, plus the platform badge on
/// the channel line where Vue puts the platform icon. The main
/// anchor goes to the external-media route and names the
/// platform in its accessible label; the channel anchor goes to
/// the external-channel route when the platform is known. A
/// live item also shows its category, linked when possible,
/// like Vue's stream category. Without a playable URL the card
/// renders inert. No thumbnail is synthesized: an external id
/// is not a YouTube id, so a missing thumbnail stays missing
/// (Vue shows the platform icon placeholder; the badge already
/// names the platform here). `on_open`, when given, fires with
/// the item URL on click, like [`VideoCard`]'s.
#[component]
pub fn ExternalVideoCard(
    item: ExternalItem,
    #[prop(optional)] on_open: Option<Callback<String>>,
    #[prop(optional)] quick_bookmark: Option<QuickBookmarkBadgeProp>,
) -> impl IntoView {
    let href = external_media_href(&item.url);
    let channel = external_channel_href(&item.platform, &item.channel_id);
    let badge = platform_badge_label(&item.platform);
    let overlay = external_duration_overlay(&item);
    let views = external_view_count_label(&item);
    let published = external_published_label(&item);
    // An empty title would leave the link without an accessible
    // name; the id is real data and identifies the target.
    let title = if !item.title.trim().is_empty() {
        item.title.clone()
    } else if !item.id.trim().is_empty() {
        item.id.clone()
    } else {
        tr("Global.Untitled", "Untitled")
    };
    let link_label = match &badge {
        Some(platform) => format!("{title} ({platform})"),
        None => title.clone(),
    };
    // Vue names an authorless platform item "Anonymous" so the
    // channel line (and its platform icon) still stands.
    let author = if !item.author.trim().is_empty() {
        item.author.clone()
    } else if badge.is_some() {
        tr("Platforms.Anonymous", "Anonymous")
    } else {
        item.channel_id.clone()
    };
    let thumbnail = image_src(&item.thumbnail).map(|src| {
        view! {
            <img
                class="thumbnailImage"
                src=src
                alt=""
                loading="lazy"
                decoding="async"
            />
        }
    });
    let avatar = channel_avatar(&item.author_avatar, &author);
    let head = view! {
        <div class="videoThumbnail">
            {thumbnail}
            {quick_bookmark.as_ref().and_then(quick_bookmark_badge_view)}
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
            let url = item.url.trim().to_owned();
            view! {
                <a
                    class="ft-list-video ft-list-item"
                    href=href
                    aria-label=link_label
                    on:click=move |_| {
                        if let Some(on_open) = on_open {
                            on_open.run(url.clone());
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
    let badge_view = badge.map(|platform| {
        let title = platform.clone();
        view! { <span class="platformBadge" title=title>{platform}</span> }
    });
    let channel_line = (!author.trim().is_empty()).then(|| match channel {
        Some(href) => view! {
            <a class="channelName" dir="auto" href=href>{avatar}<span>{author}</span>{badge_view}</a>
        }
        .into_any(),
        None => view! {
            <p class="channelName" dir="auto">{avatar}<span>{author}</span>{badge_view}</p>
        }
        .into_any(),
    });
    // Vue shows the category only on live streams.
    let category = (item.is_live && !item.category.trim().is_empty()).then(|| {
        let name = item.category.trim().to_owned();
        match external_category_href(&item.platform, &item.category_id) {
            Some(href) => view! {
                <p class="videoInfo">
                    <span class="streamCategory">
                        <a class="streamCategoryLink" dir="auto" href=href>{name}</a>
                    </span>
                </p>
            }
            .into_any(),
            None => view! {
                <p class="videoInfo">
                    <span class="streamCategory" dir="auto">{name}</span>
                </p>
            }
            .into_any(),
        }
    });
    view! {
        <article>
            {head}
            <div class="info">
                {channel_line}
                {meta_line(views, published).map(|text| view! {
                    <p class="videoInfo card-meta">{text}</p>
                })}
                {category}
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
        // Surrounding whitespace is storage noise, not part of
        // the id; encoding it would link to a different id.
        assert_eq!(
            watch_href(" dQw4w9WgXcQ ").as_deref(),
            Some("#/watch/dQw4w9WgXcQ")
        );
        assert_eq!(channel_href(" UCabc ").as_deref(), Some("#/channel/UCabc"));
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
        // An untrusted id stays one encoded path segment: no
        // traversal, query, fragment or escape smuggling.
        assert_eq!(
            thumbnail_url("../etc?x=1#y", false),
            "https://i.ytimg.com/vi/%2E%2E%2Fetc%3Fx%3D1%23y/maxresdefault.jpg"
        );
        assert_eq!(
            thumbnail_url(" a b%c'd\\e ", false),
            "https://i.ytimg.com/vi/a%20b%25c%27d%5Ce/maxresdefault.jpg"
        );
        assert_eq!(
            thumbnail_url("caf\u{e9}", true),
            "https://i.ytimg.com/vi/caf%C3%A9/oardefault.jpg"
        );
    }

    #[test]
    fn image_src_rejects_unusable_document_urls() {
        for url in [
            "https://example.test/thumb.jpg",
            "http://example.test/thumb.jpg",
            "//example.test/thumb.jpg",
            "/vi/abc/mqdefault.jpg",
            "thumb.jpg",
            "data:image/png;base64,iVBORw0KGgo=",
        ] {
            assert_eq!(image_src(url).as_deref(), Some(url), "{url}");
        }
        for url in [
            "",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "blob:https://example.test/id",
            "data:text/html,<script>1</script>",
            "https://user:pw@example.test/thumb.jpg",
            "https:///thumb.jpg",
            "https://example.test/a b.jpg",
            "/\\example.test/thumb.jpg",
        ] {
            assert_eq!(image_src(url), None, "{url}");
        }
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
        // An unusable provided URL falls back to the synthesized
        // ytimg one (with its mqdefault retry), not a broken img.
        item.video_id = "dQw4w9WgXcQ".to_owned();
        item.thumbnail_url = "javascript:alert(1)".to_owned();
        assert_eq!(
            card_thumbnail_url(&item).as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg")
        );
        assert!(thumbnail_fallback_onerror(&item).is_some());
        item.video_id.clear();
        item.thumbnail_url.clear();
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

    fn external() -> ExternalItem {
        ExternalItem {
            platform: "twitch".to_owned(),
            id: "123".to_owned(),
            url: "https://www.twitch.tv/videos/123".to_owned(),
            title: "Stream".to_owned(),
            author: "Streamer".to_owned(),
            channel_id: "streamer".to_owned(),
            author_avatar: "https://example.test/avatar.png".to_owned(),
            thumbnail: "https://example.test/thumb.jpg".to_owned(),
            published_ms: Some(1_700_000_000_000),
            duration_seconds: Some(754.0),
            view_count: Some(14_000.0),
            is_live: false,
            is_upcoming: false,
            is_audio: false,
            is_new: false,
            category: String::new(),
            category_id: String::new(),
        }
    }

    #[test]
    fn external_hrefs_are_real_hash_routes_and_reject_bad_urls() {
        assert_eq!(
            external_media_href("https://www.twitch.tv/videos/123?a=1&b=2").as_deref(),
            Some("#/external-media?url=https%3A%2F%2Fwww.twitch.tv%2Fvideos%2F123%3Fa%3D1%26b%3D2")
        );
        assert_eq!(
            external_channel_href("twitch", "streamer").as_deref(),
            Some("#/external-channel?platform=twitch&id=streamer")
        );
        assert_eq!(
            external_category_href("twitch", "509658").as_deref(),
            Some("#/external-category?platform=twitch&id=509658")
        );
        // Nothing the route parser would reject becomes an anchor.
        assert_eq!(external_media_href(""), None);
        assert_eq!(external_media_href("javascript:alert(1)"), None);
        assert_eq!(external_media_href("https://user:pw@example.test/v"), None);
        assert_eq!(external_media_href("https:///v"), None);
        assert_eq!(
            external_media_href("https://example.test\\@evil.test/v"),
            None
        );
        assert_eq!(external_channel_href("unknown-platform", "x"), None);
        assert_eq!(external_channel_href("twitch", " "), None);
        assert_eq!(external_category_href("", "1"), None);
    }

    #[test]
    fn platform_badge_names_known_and_unknown_platforms() {
        assert_eq!(platform_badge_label("twitch").as_deref(), Some("Twitch"));
        assert_eq!(
            platform_badge_label("mediaccc").as_deref(),
            Some("media.ccc.de")
        );
        assert_eq!(
            platform_badge_label("newplatform").as_deref(),
            Some("newplatform")
        );
        assert_eq!(platform_badge_label(" "), None);
    }

    #[test]
    fn external_labels_follow_live_and_upcoming_state() {
        let mut item = external();
        assert_eq!(
            external_published_label(&item).as_deref(),
            Some("2023-11-14")
        );
        assert_eq!(
            external_duration_overlay(&item),
            Some(("12:34".to_owned(), "videoDuration"))
        );
        assert_eq!(
            external_view_count_label(&item).as_deref(),
            Some("14K views")
        );
        item.is_live = true;
        assert_eq!(external_published_label(&item), None);
        assert_eq!(
            external_duration_overlay(&item),
            Some(("LIVE".to_owned(), "videoDuration live"))
        );
        assert_eq!(
            external_view_count_label(&item).as_deref(),
            Some("14K watching")
        );
        item.is_live = false;
        item.is_upcoming = true;
        assert_eq!(
            external_published_label(&item).as_deref(),
            Some("2023-11-14")
        );
        assert_eq!(
            external_duration_overlay(&item),
            Some(("UPCOMING".to_owned(), "videoDuration upcoming"))
        );
        assert_eq!(external_view_count_label(&item), None);
        item.is_upcoming = false;
        item.duration_seconds = Some(0.5);
        item.view_count = None;
        item.published_ms = None;
        assert_eq!(external_duration_overlay(&item), None);
        assert_eq!(external_view_count_label(&item), None);
        assert_eq!(external_published_label(&item), None);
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
        // Negative is the unknown sentinel, not "0 views".
        item.view_count = Some(-1);
        assert_eq!(view_count_label(&item), None);
    }
}
