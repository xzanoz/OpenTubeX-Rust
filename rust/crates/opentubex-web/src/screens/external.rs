//! External platform and Twitch screens, parity gap 5 of
//! `.batch/audit-paritas-20261223.md`.
//!
//! Sources: `src/platforms/routes.js` (platform metadata and the
//! channel/playlist/category route shapes), `src/platforms/types.js`
//! (the `PlatformItem`/`PlatformChannel`/`PlatformPlaylist`/
//! `PlatformCategory` document shapes), `src/platforms/mediaccc.js`
//! (the one platform carried end to end here: a conference document
//! from `api.media.ccc.de` becomes a channel plus its talks, newest
//! first, each talk linking to the external-media route), and the
//! views `ExternalMedia`, `ExternalChannel`, `ExternalPlaylist`,
//! `ExternalCategory`, `TwitchPage` under `src/renderer/views`.
//!
//! Caller boundary, same as the other screens: these components never
//! fetch. The shell supplies documents and callbacks; playback of an
//! item URL (yt-dlp in the Vue app) stays with the shell, so the play
//! link is the `#/external-media?url=...` hash route `ExternalMedia.vue`
//! reads, and the original page stays one anchor away. Twitch chat,
//! rewards, account, filters and following lists are not here yet;
//! the Twitch screen is the browse surface (live streams and top
//! categories) plus search hand-off. Wiring (module registration,
//! route parameters, fetching) is the coordinator's, not this file's.

use leptos::prelude::*;
use serde_json::Value;

use crate::i18n::{tr, tr_format};
use crate::screens::home::FeedStatus;
use crate::screens::misc::{format_count, format_duration};

// ---------------------------------------------------------------- metadata

/// One platform as `PLATFORM_METADATA` in `src/platforms/routes.js`
/// knows it without loading its scraper module, in the usual order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlatformMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub live_streams: bool,
    pub channel_tabs: &'static [&'static str],
}

pub const PLATFORMS: &[PlatformMeta] = &[
    PlatformMeta {
        id: "twitch",
        name: "Twitch",
        live_streams: true,
        channel_tabs: &["videos", "clips"],
    },
    PlatformMeta {
        id: "soundcloud",
        name: "SoundCloud",
        live_streams: false,
        channel_tabs: &["tracks", "playlists"],
    },
    PlatformMeta {
        id: "odysee",
        name: "Odysee",
        live_streams: false,
        channel_tabs: &["videos", "playlists"],
    },
    PlatformMeta {
        id: "rumble",
        name: "Rumble",
        live_streams: true,
        channel_tabs: &["videos"],
    },
    PlatformMeta {
        id: "dailymotion",
        name: "Dailymotion",
        live_streams: true,
        channel_tabs: &["videos", "playlists"],
    },
    PlatformMeta {
        id: "bilibili",
        name: "Bilibili",
        live_streams: true,
        channel_tabs: &["videos", "playlists"],
    },
    PlatformMeta {
        id: "mediaccc",
        name: "media.ccc.de",
        live_streams: false,
        channel_tabs: &["videos"],
    },
    PlatformMeta {
        id: "peertube",
        name: "PeerTube",
        live_streams: true,
        channel_tabs: &["videos", "playlists"],
    },
];

/// `getPlatformMetadata` without the throw: unknown ids stay unknown.
pub fn platform_meta(id: &str) -> Option<&'static PlatformMeta> {
    PLATFORMS.iter().find(|platform| platform.id == id)
}

/// Display name for a platform id, the id itself when unknown, so a
/// document from a newer build still names its source.
pub fn platform_name(id: &str) -> &str {
    platform_meta(id).map_or(id, |platform| platform.name)
}

// ---------------------------------------------------------------- models

fn text(doc: &Value, key: &str) -> String {
    doc.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_owned()
}

/// `count` in `src/platforms/normalize.js`: a finite, non-negative
/// number, nothing else.
fn count(doc: &Value, key: &str) -> Option<i64> {
    doc.get(key)
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| value as i64)
}

/// `httpsUrl` in `src/platforms/normalize.js`, reduced to what the
/// screens need: an https address without credentials, else empty.
fn https_url(value: &str) -> String {
    let Some(rest) = value.strip_prefix("https://") else {
        return String::new();
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return String::new();
    }
    value.to_owned()
}

/// A video, track, clip or live stream (`PlatformItem`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalItem {
    pub platform: String,
    pub id: String,
    /// The page playback opens; empty means nothing to play.
    pub url: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub thumbnail: String,
    /// Milliseconds since 1970.
    pub published: Option<i64>,
    /// Seconds.
    pub duration: Option<i64>,
    pub view_count: Option<i64>,
    pub is_live: bool,
    pub category: String,
    pub category_id: String,
}

impl ExternalItem {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            platform: text(doc, "platform"),
            id: text(doc, "id"),
            url: https_url(&text(doc, "url")),
            title: text(doc, "title"),
            author: text(doc, "author"),
            channel_id: text(doc, "channelId"),
            thumbnail: https_url(&text(doc, "thumbnail")),
            published: count(doc, "published"),
            duration: count(doc, "duration"),
            view_count: count(doc, "viewCount"),
            is_live: doc.get("isLive").and_then(Value::as_bool).unwrap_or(false),
            category: text(doc, "category"),
            category_id: text(doc, "categoryId"),
        }
    }

    /// Hash route that plays this item, or `None` without a URL.
    pub fn play_href(&self) -> Option<String> {
        external_media_href(&self.url)
    }
}

/// A channel on an external platform (`PlatformChannel`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalChannel {
    pub platform: String,
    pub id: String,
    pub name: String,
    pub url: String,
    pub avatar: String,
    pub description: String,
    pub follower_count: Option<i64>,
}

impl ExternalChannel {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            platform: text(doc, "platform"),
            id: text(doc, "id"),
            name: text(doc, "name"),
            url: https_url(&text(doc, "url")),
            avatar: https_url(&text(doc, "avatar")),
            description: text(doc, "description"),
            follower_count: count(doc, "followerCount"),
        }
    }
}

/// A playlist on an external platform (`PlatformPlaylist`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalPlaylist {
    pub platform: String,
    pub id: String,
    pub url: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub thumbnail: String,
    pub item_count: Option<i64>,
}

impl ExternalPlaylist {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            platform: text(doc, "platform"),
            id: text(doc, "id"),
            url: https_url(&text(doc, "url")),
            title: text(doc, "title"),
            author: text(doc, "author"),
            channel_id: text(doc, "channelId"),
            thumbnail: https_url(&text(doc, "thumbnail")),
            item_count: count(doc, "itemCount"),
        }
    }
}

/// A game or topic live streams belong to (`PlatformCategory`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalCategory {
    pub platform: String,
    pub id: String,
    pub name: String,
    pub url: String,
    pub thumbnail: String,
    pub viewer_count: Option<i64>,
    pub description: String,
}

impl ExternalCategory {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            platform: text(doc, "platform"),
            id: text(doc, "id"),
            name: text(doc, "name"),
            url: https_url(&text(doc, "url")),
            thumbnail: https_url(&text(doc, "thumbnail")),
            viewer_count: count(doc, "viewerCount"),
            description: text(doc, "description"),
        }
    }
}

pub fn items_from_value(doc: &Value) -> Vec<ExternalItem> {
    doc.as_array()
        .map(|items| items.iter().map(ExternalItem::from_value).collect())
        .unwrap_or_default()
}

pub fn categories_from_value(doc: &Value) -> Vec<ExternalCategory> {
    doc.as_array()
        .map(|items| items.iter().map(ExternalCategory::from_value).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------- hrefs

/// Percent-encode one query value; everything outside the unreserved
/// set goes, so a URL survives as a single `url=` value.
fn encode_query(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// `#/external-media?url=...`, the route `ExternalMedia.vue` plays.
pub fn external_media_href(url: &str) -> Option<String> {
    (!url.trim().is_empty()).then(|| format!("#/external-media?url={}", encode_query(url.trim())))
}

/// `#/external-channel?platform=...&id=...` (`getPlatformChannelRoute`).
pub fn external_channel_href(platform: &str, id: &str) -> Option<String> {
    (!platform.is_empty() && !id.is_empty()).then(|| {
        format!(
            "#/external-channel?platform={}&id={}",
            encode_query(platform),
            encode_query(id)
        )
    })
}

/// `#/external-playlist?platform=...&id=...` (`getPlatformPlaylistRoute`).
pub fn external_playlist_href(platform: &str, id: &str) -> Option<String> {
    (!platform.is_empty() && !id.is_empty()).then(|| {
        format!(
            "#/external-playlist?platform={}&id={}",
            encode_query(platform),
            encode_query(id)
        )
    })
}

/// `#/external-category?platform=...&id=...` (`getPlatformCategoryRoute`).
pub fn external_category_href(platform: &str, id: &str) -> Option<String> {
    (!platform.is_empty() && !id.is_empty()).then(|| {
        format!(
            "#/external-category?platform={}&id={}",
            encode_query(platform),
            encode_query(id)
        )
    })
}

// ---------------------------------------------------------------- media.ccc.de

const MEDIACCC_API: &str = "https://api.media.ccc.de/public";

/// The document the shell fetches for one conference (channel).
pub fn mediaccc_conference_url(acronym: &str) -> Option<String> {
    is_mediaccc_acronym(acronym)
        .then(|| format!("{MEDIACCC_API}/conferences/{}", encode_query(acronym)))
}

/// `ACRONYM_PATTERN` in mediaccc.js: word characters, dots, spaces
/// and dashes, 1 to 100 long, never dots only.
fn is_mediaccc_acronym(value: &str) -> bool {
    let len = value.chars().count();
    (1..=100).contains(&len)
        && !value.chars().all(|c| c == '.')
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ' ' | '-'))
}

/// Only talk pages on the site qualify; playback opens this page.
fn mediaccc_talk_url(value: &str) -> String {
    let url = https_url(value);
    let Some(rest) = url.strip_prefix("https://") else {
        return String::new();
    };
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, path),
        None => return String::new(),
    };
    if matches!(authority, "media.ccc.de" | "www.media.ccc.de") && path.starts_with("v/") {
        url
    } else {
        String::new()
    }
}

/// The acronym at the end of a conference's API URL.
pub fn mediaccc_conference_acronym(value: &str) -> String {
    let prefix = format!("{MEDIACCC_API}/conferences/");
    let Some(rest) = https_url(value).strip_prefix(&prefix).map(str::to_owned) else {
        return String::new();
    };
    let decoded = percent_decode(&rest);
    if is_mediaccc_acronym(&decoded) {
        decoded
    } else {
        String::new()
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = |at: usize| (bytes.get(at).copied().unwrap_or(0) as char).to_digit(16);
        if bytes[index] == b'%' {
            if let (Some(high), Some(low)) = (hex(index + 1), hex(index + 2)) {
                decoded.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// `dateTimestamp` for the ISO dates the API returns
/// (`2024-12-27`, `2024-12-27T10:00:00.000+01:00`): milliseconds
/// since 1970, `None` for anything else.
fn iso_timestamp_ms(value: &str) -> Option<i64> {
    let (date, time) = match value.split_once('T') {
        Some((date, time)) => (date, Some(time)),
        None => (value, None),
    };
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from civil date (Howard Hinnant's algorithm).
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted - era * 400;
    let month_prime = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let mut seconds = (era * 146_097 + day_of_era - 719_468) * 86_400;
    if let Some(time) = time {
        let (clock, offset_seconds) = split_utc_offset(time)?;
        let mut clock_parts = clock.split(':');
        let hour: i64 = clock_parts.next()?.parse().ok()?;
        let minute: i64 = clock_parts.next().unwrap_or("0").parse().ok()?;
        let second: f64 = clock_parts.next().unwrap_or("0").parse().ok()?;
        if hour > 23 || minute > 59 || !(0.0..60.0).contains(&second) {
            return None;
        }
        seconds += hour * 3600 + minute * 60 - offset_seconds;
        return Some(
            seconds * 1000 + (second.fract() * 1000.0) as i64 + second.trunc() as i64 * 1000,
        );
    }
    Some(seconds * 1000)
}

/// Splits `10:00:00.000+01:00` into its clock part and offset seconds.
fn split_utc_offset(time: &str) -> Option<(&str, i64)> {
    if let Some(clock) = time.strip_suffix('Z') {
        return Some((clock, 0));
    }
    let sign_at = time.rfind(['+', '-'])?;
    let (clock, offset) = time.split_at(sign_at);
    let mut parts = offset[1..].split(':');
    let hours: i64 = parts.next()?.parse().ok()?;
    let minutes: i64 = parts.next().unwrap_or("0").parse().ok()?;
    let sign = if offset.starts_with('-') { -1 } else { 1 };
    Some((clock, sign * (hours * 3600 + minutes * 60)))
}

/// `getConference` in mediaccc.js over an already-fetched document:
/// the conference as a channel and its talks newest first. `None`
/// when the document is not a conference.
pub fn mediaccc_conference_from_value(doc: &Value) -> Option<(ExternalChannel, Vec<ExternalItem>)> {
    let acronym = text(doc, "acronym");
    if !is_mediaccc_acronym(&acronym) {
        return None;
    }
    let channel = ExternalChannel {
        platform: "mediaccc".to_owned(),
        name: {
            let title = text(doc, "title");
            if title.is_empty() {
                acronym.clone()
            } else {
                title
            }
        },
        url: format!("https://media.ccc.de/c/{}", encode_query(&acronym)),
        avatar: https_url(&text(doc, "logo_url")),
        description: text(doc, "description"),
        id: acronym,
        follower_count: None,
    };
    let mut items: Vec<ExternalItem> = doc
        .get("events")
        .and_then(Value::as_array)
        .map(|events| {
            events
                .iter()
                .filter_map(|event| mediaccc_event(event, &channel))
                .collect()
        })
        .unwrap_or_default();
    items.sort_by_key(|item| std::cmp::Reverse(item.published.unwrap_or(0)));
    Some((channel, items))
}

/// `parseEvent` in mediaccc.js for a talk its conference lists.
fn mediaccc_event(event: &Value, channel: &ExternalChannel) -> Option<ExternalItem> {
    let guid = text(event, "guid");
    let url = mediaccc_talk_url(&text(event, "frontend_link"));
    if guid.is_empty() || url.is_empty() {
        return None;
    }
    let author = if channel.name.is_empty() {
        text(event, "conference_title")
    } else {
        channel.name.clone()
    };
    let title = text(event, "title");
    Some(ExternalItem {
        platform: "mediaccc".to_owned(),
        id: guid,
        url,
        title: if title.is_empty() {
            author.clone()
        } else {
            title
        },
        author,
        channel_id: channel.id.clone(),
        thumbnail: {
            let thumb = https_url(&text(event, "thumb_url"));
            if thumb.is_empty() {
                https_url(&text(event, "poster_url"))
            } else {
                thumb
            }
        },
        published: iso_timestamp_ms(&text(event, "release_date"))
            .or_else(|| iso_timestamp_ms(&text(event, "date"))),
        duration: count(event, "length")
            .filter(|value| *value > 0)
            .or_else(|| count(event, "duration")),
        view_count: count(event, "view_count"),
        is_live: false,
        category: String::new(),
        category_id: String::new(),
    })
}

// ---------------------------------------------------------------- components

fn status_view(
    status: &FeedStatus,
    platform: &str,
    on_retry: Option<Callback<()>>,
) -> Option<impl IntoView> {
    match status {
        FeedStatus::Loading => Some(
            view! {
                <p class="externalStatus" role="status">{tr("Global.Loading", "Loading…")}</p>
            }
            .into_any(),
        ),
        FeedStatus::Error(message) => {
            let message = if message.is_empty() {
                tr_format(
                    "Platforms.Load Error",
                    "Could not load from {platform}.",
                    &[("platform", platform_name(platform))],
                )
            } else {
                message.clone()
            };
            Some(
                view! {
                    <div class="externalStatus" role="alert">
                        <p>{message}</p>
                        {on_retry.map(|retry| view! {
                            <button on:click=move |_| retry.run(())>
                                {tr("User Playlists.SinglePlaylistView.Retry", "Retry")}
                            </button>
                        })}
                    </div>
                }
                .into_any(),
            )
        }
        FeedStatus::Ready => None,
    }
}

/// One item card: thumbnail and title play it, the author opens its
/// channel, the category opens its category page. An item without a
/// URL renders inert, like the video card without an id.
#[component]
pub fn ExternalItemCard(item: ExternalItem) -> impl IntoView {
    let play = item.play_href();
    let channel = external_channel_href(&item.platform, &item.channel_id);
    let category = external_category_href(&item.platform, &item.category_id);
    let meta = {
        let mut parts = Vec::new();
        if item.is_live {
            parts.push(tr("Global.Live", "Live"));
        }
        if let Some(views) = item.view_count {
            parts.push(format!(
                "{} {}",
                format_count(views),
                tr("Global.Views", "views")
            ));
        }
        if let Some(duration) = item.duration.filter(|_| !item.is_live) {
            parts.push(format_duration(duration));
        }
        parts.join(" · ")
    };
    let title = if item.title.is_empty() {
        tr("Global.Untitled", "Untitled")
    } else {
        item.title.clone()
    };
    view! {
        <article class="externalItemCard">
            {(!item.thumbnail.is_empty()).then(|| {
                let thumb = view! {
                    <img class="externalThumb" src=item.thumbnail.clone() alt="" loading="lazy" />
                };
                match play.clone() {
                    Some(href) => view! { <a href=href>{thumb}</a> }.into_any(),
                    None => thumb.into_any(),
                }
            })}
            <h3 class="externalItemTitle">
                {match play {
                    Some(href) => view! { <a href=href>{title}</a> }.into_any(),
                    None => view! { <span>{title}</span> }.into_any(),
                }}
            </h3>
            {(!item.author.is_empty()).then(|| {
                let author = item.author.clone();
                match channel {
                    Some(href) => view! {
                        <p class="externalItemAuthor"><a href=href>{author}</a></p>
                    }.into_any(),
                    None => view! { <p class="externalItemAuthor">{author}</p> }.into_any(),
                }
            })}
            {(!meta.is_empty()).then(|| view! { <p class="externalItemMeta">{meta}</p> })}
            {(!item.category.is_empty()).then(|| {
                let name = item.category.clone();
                match category {
                    Some(href) => view! {
                        <p class="externalItemCategory"><a href=href>{name}</a></p>
                    }.into_any(),
                    None => view! { <p class="externalItemCategory">{name}</p> }.into_any(),
                }
            })}
        </article>
    }
}

fn item_list(items: Vec<ExternalItem>, empty: String) -> AnyView {
    if items.is_empty() {
        view! { <p class="externalEmpty">{empty}</p> }.into_any()
    } else {
        view! {
            <div class="externalItemList">
                {items.into_iter().map(|item| view! {
                    <ExternalItemCard item=item />
                }).collect_view()}
            </div>
        }
        .into_any()
    }
}

/// External channel page: header, description, its items. Tabs and
/// following stay with the shell until their data is wired.
#[component]
pub fn ExternalChannelScreen(
    channel: ExternalChannel,
    items: Vec<ExternalItem>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let heading = if channel.name.is_empty() {
        platform_name(&channel.platform).to_owned()
    } else {
        channel.name.clone()
    };
    view! {
        <section class="externalChannelPage">
            <h2>{heading}</h2>
            <p class="externalPlatform">{platform_name(&channel.platform).to_owned()}</p>
            {(!channel.avatar.is_empty()).then(|| view! {
                <img class="externalAvatar" src=channel.avatar.clone() alt="" loading="lazy" />
            })}
            {channel.follower_count.map(|followers| view! {
                <p class="externalFollowers">
                    {format!("{} {}", format_count(followers), tr("Channel.Followers", "followers"))}
                </p>
            })}
            {(!channel.description.is_empty()).then(|| view! {
                <p class="externalDescription">{channel.description.clone()}</p>
            })}
            {(!channel.url.is_empty()).then(|| view! {
                <p><a href=channel.url.clone() target="_blank" rel="noreferrer">
                    {tr("Platforms.Open Original", "Open original page")}
                </a></p>
            })}
            {status_view(&status, &channel.platform, on_retry)}
            {item_list(items, tr("Platforms.No Items", "Nothing here yet."))}
        </section>
    }
}

/// External playlist page: header and its items in playlist order.
#[component]
pub fn ExternalPlaylistScreen(
    playlist: ExternalPlaylist,
    items: Vec<ExternalItem>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let heading = if playlist.title.is_empty() {
        platform_name(&playlist.platform).to_owned()
    } else {
        playlist.title.clone()
    };
    view! {
        <section class="externalPlaylistPage">
            <h2>{heading}</h2>
            <p class="externalPlatform">{platform_name(&playlist.platform).to_owned()}</p>
            {(!playlist.thumbnail.is_empty()).then(|| view! {
                <img class="externalThumb" src=playlist.thumbnail.clone() alt="" loading="lazy" />
            })}
            {(!playlist.author.is_empty()).then(|| {
                let author = playlist.author.clone();
                match external_channel_href(&playlist.platform, &playlist.channel_id) {
                    Some(href) => view! {
                        <p class="externalItemAuthor"><a href=href>{author}</a></p>
                    }.into_any(),
                    None => view! { <p class="externalItemAuthor">{author}</p> }.into_any(),
                }
            })}
            {playlist.item_count.map(|count| view! {
                <p class="externalItemMeta">
                    {format!("{} {}", format_count(count), tr("Global.Videos", "videos"))}
                </p>
            })}
            {status_view(&status, &playlist.platform, on_retry)}
            {item_list(items, tr("Platforms.No Items", "Nothing here yet."))}
        </section>
    }
}

/// External category page: header and the streams or videos in it.
#[component]
pub fn ExternalCategoryScreen(
    category: ExternalCategory,
    items: Vec<ExternalItem>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let heading = if category.name.is_empty() {
        platform_name(&category.platform).to_owned()
    } else {
        category.name.clone()
    };
    view! {
        <section class="externalCategoryPage">
            <h2>{heading}</h2>
            <p class="externalPlatform">{platform_name(&category.platform).to_owned()}</p>
            {(!category.thumbnail.is_empty()).then(|| view! {
                <img class="externalThumb" src=category.thumbnail.clone() alt="" loading="lazy" />
            })}
            {category.viewer_count.map(|viewers| view! {
                <p class="externalItemMeta">
                    {format!("{} {}", format_count(viewers), tr("Twitch Page.Viewers", "viewers"))}
                </p>
            })}
            {(!category.description.is_empty()).then(|| view! {
                <p class="externalDescription">{category.description.clone()}</p>
            })}
            {status_view(&status, &category.platform, on_retry)}
            {item_list(items, tr("Platforms.No Items", "Nothing here yet."))}
        </section>
    }
}

/// External media page shell: what is about to play, the play route
/// itself, and the original page. The player (yt-dlp stream in the
/// Vue app) mounts here once the shell supplies it; until then the
/// page says so instead of pretending to play.
#[component]
pub fn ExternalMediaScreen(
    item: ExternalItem,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let heading = if item.title.is_empty() {
        platform_name(&item.platform).to_owned()
    } else {
        item.title.clone()
    };
    view! {
        <section class="externalMediaPage">
            <h2>{heading}</h2>
            <p class="externalPlatform">{platform_name(&item.platform).to_owned()}</p>
            {(!item.thumbnail.is_empty()).then(|| view! {
                <img class="externalThumb" src=item.thumbnail.clone() alt="" loading="lazy" />
            })}
            {(!item.author.is_empty()).then(|| {
                let author = item.author.clone();
                match external_channel_href(&item.platform, &item.channel_id) {
                    Some(href) => view! {
                        <p class="externalItemAuthor"><a href=href>{author}</a></p>
                    }.into_any(),
                    None => view! { <p class="externalItemAuthor">{author}</p> }.into_any(),
                }
            })}
            {status_view(&status, &item.platform, on_retry)}
            {(!item.url.is_empty()).then(|| view! {
                <p><a href=item.url.clone() target="_blank" rel="noreferrer">
                    {tr("Platforms.Open Original", "Open original page")}
                </a></p>
            })}
        </section>
    }
}

/// Twitch browse page: search hand-off, live streams and top
/// categories in two tabs, each entry linking onward (stream to the
/// external-media route, category to its category page). Following,
/// filters and chat wait for their data and account wiring.
#[component]
pub fn TwitchScreen(
    live: Vec<ExternalItem>,
    categories: Vec<ExternalCategory>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_search: Option<Callback<String>>,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let (tab, set_tab) = signal("live".to_owned());
    let (query, set_query) = signal(String::new());
    let submit_search = move |_| {
        if let Some(search) = on_search {
            search.run(query.get());
        }
    };
    view! {
        <section class="twitchPage">
            <h2>{tr("Twitch Page.Title", "Twitch")}</h2>
            {on_search.is_some().then(|| view! {
                <div class="twitchSearch">
                    <input
                        type="search"
                        maxlength="200"
                        placeholder=tr("Twitch Page.Search Placeholder", "Search Twitch")
                        aria-label=tr("Twitch Page.Search", "Search")
                        prop:value=move || query.get()
                        on:input=move |event| set_query.set(event_target_value(&event))
                        on:keydown=move |event: leptos::ev::KeyboardEvent| {
                            if event.key() == "Enter" {
                                submit_search(());
                            }
                        }
                    />
                    <button on:click=move |_| submit_search(())>
                        {tr("Twitch Page.Search", "Search")}
                    </button>
                </div>
            })}
            <div role="tablist" aria-label=tr("Twitch Page.Title", "Twitch")>
                <button
                    role="tab"
                    aria-selected=move || (tab.get() == "live").to_string()
                    on:click=move |_| set_tab.set("live".to_owned())
                >
                    {tr("Global.Live", "Live")}
                </button>
                <button
                    role="tab"
                    aria-selected=move || (tab.get() == "categories").to_string()
                    on:click=move |_| set_tab.set("categories".to_owned())
                >
                    {tr("Twitch Page.Categories", "Categories")}
                </button>
            </div>
            {status_view(&status, "twitch", on_retry)}
            {move || {
                if tab.get() == "categories" {
                    if categories.is_empty() {
                        view! {
                            <p class="externalEmpty">
                                {tr("Platforms.No Items", "Nothing here yet.")}
                            </p>
                        }.into_any()
                    } else {
                        view! {
                            <div class="externalItemList">
                                {categories.clone().into_iter().map(|category| {
                                    let name = category.name.clone();
                                    let href = external_category_href(
                                        &category.platform,
                                        &category.id,
                                    );
                                    view! {
                                        <article class="externalItemCard">
                                            {(!category.thumbnail.is_empty()).then(|| view! {
                                                <img
                                                    class="externalThumb"
                                                    src=category.thumbnail.clone()
                                                    alt=""
                                                    loading="lazy"
                                                />
                                            })}
                                            <h3 class="externalItemTitle">
                                                {match href {
                                                    Some(href) => view! {
                                                        <a href=href>{name}</a>
                                                    }.into_any(),
                                                    None => view! {
                                                        <span>{name}</span>
                                                    }.into_any(),
                                                }}
                                            </h3>
                                            {category.viewer_count.map(|viewers| view! {
                                                <p class="externalItemMeta">
                                                    {format!(
                                                        "{} {}",
                                                        format_count(viewers),
                                                        tr("Twitch Page.Viewers", "viewers"),
                                                    )}
                                                </p>
                                            })}
                                        </article>
                                    }
                                }).collect_view()}
                            </div>
                        }.into_any()
                    }
                } else {
                    item_list(
                        live.clone(),
                        tr("Twitch Page.No Live Streams", "No live streams right now."),
                    )
                }
            }}
        </section>
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn platform_metadata_matches_routes_js_order_and_names() {
        let ids: Vec<_> = PLATFORMS.iter().map(|platform| platform.id).collect();
        assert_eq!(
            ids,
            [
                "twitch",
                "soundcloud",
                "odysee",
                "rumble",
                "dailymotion",
                "bilibili",
                "mediaccc",
                "peertube"
            ]
        );
        assert_eq!(platform_name("mediaccc"), "media.ccc.de");
        assert_eq!(platform_name("unknown"), "unknown");
        assert!(platform_meta("twitch").unwrap().live_streams);
    }

    #[test]
    fn hrefs_encode_query_values() {
        assert_eq!(
            external_media_href("https://media.ccc.de/v/talk-1").as_deref(),
            Some("#/external-media?url=https%3A%2F%2Fmedia.ccc.de%2Fv%2Ftalk-1")
        );
        assert_eq!(
            external_channel_href("mediaccc", "38c3").as_deref(),
            Some("#/external-channel?platform=mediaccc&id=38c3")
        );
        assert_eq!(external_category_href("twitch", ""), None);
        assert_eq!(external_media_href("  "), None);
    }

    #[test]
    fn item_from_value_drops_unsafe_urls_and_counts() {
        let item = ExternalItem::from_value(&json!({
            "platform": "twitch", "id": "1", "url": "http://twitch.tv/x",
            "title": " Stream ", "viewCount": -5, "isLive": true
        }));
        assert_eq!(item.url, "");
        assert_eq!(item.title, "Stream");
        assert_eq!(item.view_count, None);
        assert!(item.is_live);
        assert_eq!(item.play_href(), None);
    }

    #[test]
    fn mediaccc_conference_becomes_channel_and_talks_newest_first() {
        let doc = json!({
            "acronym": "38c3", "title": "38th Chaos Communication Congress",
            "logo_url": "https://static.media.ccc.de/logo.png",
            "events": [
                { "guid": "old", "title": "Old talk",
                  "frontend_link": "https://media.ccc.de/v/old",
                  "release_date": "2024-12-27T10:00:00.000+01:00", "length": 1800 },
                { "guid": "new", "title": "New talk",
                  "frontend_link": "https://media.ccc.de/v/new",
                  "thumb_url": "https://static.media.ccc.de/new.jpg",
                  "release_date": "2024-12-28", "view_count": 42 },
                { "guid": "offsite", "title": "Offsite",
                  "frontend_link": "https://example.com/v/offsite" },
                { "title": "No guid", "frontend_link": "https://media.ccc.de/v/x" }
            ]
        });
        let (channel, items) = mediaccc_conference_from_value(&doc).unwrap();
        assert_eq!(channel.platform, "mediaccc");
        assert_eq!(channel.url, "https://media.ccc.de/c/38c3");
        let ids: Vec<_> = items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, ["new", "old"]);
        assert_eq!(items[0].author, channel.name);
        assert_eq!(items[0].view_count, Some(42));
        assert_eq!(items[1].duration, Some(1800));
        assert_eq!(
            items[0].play_href().as_deref(),
            Some("#/external-media?url=https%3A%2F%2Fmedia.ccc.de%2Fv%2Fnew")
        );
        assert_eq!(
            mediaccc_conference_from_value(&json!({ "acronym": ".." })),
            None
        );
        assert_eq!(
            mediaccc_conference_url("38c3").as_deref(),
            Some("https://api.media.ccc.de/public/conferences/38c3")
        );
        assert_eq!(mediaccc_conference_url("../etc"), None);
    }

    #[test]
    fn iso_timestamps_parse_dates_offsets_and_reject_garbage() {
        assert_eq!(iso_timestamp_ms("1970-01-01"), Some(0));
        assert_eq!(iso_timestamp_ms("1970-01-01T01:00:00+01:00"), Some(0));
        assert_eq!(iso_timestamp_ms("1970-01-02T00:00:00Z"), Some(86_400_000));
        assert_eq!(iso_timestamp_ms("not a date"), None);
        assert_eq!(iso_timestamp_ms("2024-13-01"), None);
    }
}
