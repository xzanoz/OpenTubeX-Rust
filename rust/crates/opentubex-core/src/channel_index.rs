//! Port of `src/channelIndex.js`: the pure logic of the local index of
//! channel pages (document IDs, item titles/dates, tab ranks, write
//! splitting, ordering, unlisted videos, playlist counts and the checks
//! on writes from windows). Tests mirror `tests/unit/channel-index.test.mjs`
//! where it covers this file directly.
//!
//! Caller boundary: storage (the datastore handlers) stays with the
//! caller, as do loosely typed JS values. Items arrive as the typed
//! fields below; a string/date `published` is parsed by the caller
//! (`Date.parse` / `Date.getTime`) into milliseconds, and record-ness of
//! write payloads is reported through the `*_is_record` /
//! `*_all_records` flags, since a non-record cannot be represented here.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

pub const CHANNEL_INDEX_TABS: [&str; 9] = [
    "videos",
    "shorts",
    "live",
    "releases",
    "podcasts",
    "courses",
    "shows",
    "playlists",
    "community",
];
/// The tabs whose items are videos.
pub const CHANNEL_INDEX_VIDEO_TABS: [&str; 3] = ["videos", "shorts", "live"];
/// Videos of a channel found only in its playlists, see [`find_unlisted_videos`].
pub const UNLISTED_VIDEOS: &str = "unlisted";

/// Limits for writes from windows, which the main process checks.
pub const MAX_ITEMS_PER_WRITE: usize = 20_000;
/// The smallest gap between ranks that new items get, far above what doubles resolve.
const MIN_RANK_GAP: f64 = 1.0 / 1_048_576.0; // 2^-20

/// `^[\w-]{1,128}$`, where `\w` is ASCII word characters in JS.
pub fn is_channel_index_id(id: Option<&str>) -> bool {
    match id {
        Some(id) => {
            !id.is_empty()
                && id.len() <= 128
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        }
        None => false,
    }
}

pub fn channel_document_id(channel_id: &str) -> String {
    format!("c:{channel_id}")
}

pub fn item_document_id(tab: &str, channel_id: &str, item_id: &str) -> String {
    format!("i:{tab}:{channel_id}:{item_id}")
}

pub fn playlist_document_id(playlist_id: &str) -> String {
    format!("p:{playlist_id}")
}

/// The ID fields of an item as lists show them, in fallback order. A
/// field that is present but not a string is `Some(None)` here only if
/// the caller maps it so; JS takes the first non-nullish field, so the
/// caller passes `None` for a missing/nullish field and the string
/// otherwise, with a non-string value failing the ID check either way.
#[derive(Clone, Copy, Default)]
pub struct ItemIds<'a> {
    pub video_id: Option<&'a str>,
    pub playlist_id: Option<&'a str>,
    pub post_id: Option<&'a str>,
}

/// The ID of a video, playlist or post as lists show them.
pub fn channel_index_item_id(item: Option<ItemIds<'_>>) -> Option<&str> {
    let item = item?;
    let id = item.video_id.or(item.playlist_id).or(item.post_id);
    if is_channel_index_id(id) {
        id
    } else {
        None
    }
}

fn text_of(html: &str) -> String {
    // Strip tags: `<[^>]*>` replaced by a space. An unterminated `<`
    // is not a tag and stays.
    let mut stripped = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        stripped.push_str(&rest[..open]);
        match rest[open..].find('>') {
            Some(close) => {
                stripped.push(' ');
                rest = &rest[open + close + 1..];
            }
            None => {
                stripped.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    stripped.push_str(rest);

    // One pass over entities, so `&amp;lt;` stays `&lt;`.
    const ENTITIES: [(&str, &str); 5] = [
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
    ];
    let mut decoded = String::with_capacity(stripped.len());
    let mut rest = stripped.as_str();
    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        let tail = &rest[at..];
        match ENTITIES.iter().find(|(entity, _)| tail.starts_with(entity)) {
            Some((entity, replacement)) => {
                decoded.push_str(replacement);
                rest = &tail[entity.len()..];
            }
            None => {
                decoded.push('&');
                rest = &tail[1..];
            }
        }
    }
    decoded.push_str(rest);

    // `\s+` collapsed to one space, then trimmed. Rust whitespace and
    // JS `\s` agree on the usual space characters.
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text a search looks at: titles, and the text of posts. A
/// non-string `title`/`postText` is passed as `None`.
pub fn channel_index_item_title(title: Option<&str>, post_text: Option<&str>) -> String {
    if let Some(title) = title {
        return title.to_string();
    }
    if let Some(post_text) = post_text {
        return text_of(post_text);
    }
    String::new()
}

/// When an item was published, as far as known. The caller resolves
/// `published ?? publishedTime ?? publishedDate` and parses strings and
/// dates to milliseconds (`None` for an unparseable string, mirroring
/// `Date.parse` returning NaN); a value of any other type is `Other`.
#[derive(Clone, Copy, PartialEq)]
pub enum PublishedValue {
    Missing,
    Milliseconds(Option<f64>),
    Other,
}

pub fn channel_index_item_published(value: PublishedValue) -> Option<f64> {
    match value {
        PublishedValue::Milliseconds(Some(time)) if time.is_finite() && time > 0.0 => Some(time),
        _ => None,
    }
}

/// Whether a video is live or upcoming, which must not be marked watched
/// when opened externally. Local API lists name live videos `liveNow`.
/// The flags are the JS `=== true` results; `premiere_timestamp` is the
/// raw value, passed through as in the original.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveState {
    pub is_live: bool,
    pub is_upcoming: bool,
    pub premiere_timestamp: Option<f64>,
}

pub fn channel_index_live_state(
    is_live: bool,
    live_now: bool,
    is_upcoming: bool,
    premiere_timestamp: Option<f64>,
) -> LiveState {
    LiveState {
        is_live: is_live || live_now,
        is_upcoming,
        premiere_timestamp,
    }
}

/// Where a newest-first list sits in the tab: from its newest item, from
/// its oldest, or in an order other than by date, such as by popularity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RankAnchor {
    Top,
    Bottom,
    /// Another order; nothing new is ranked.
    Unordered,
}

/// The ranks of a newest-first list of items. Items already in the tab
/// keep their rank, and new ones get ranks between their neighbors, so
/// that the tab stays in order across partial lists such as feed
/// refreshes and pages. `None` when the stored ranks leave too little
/// room between them, see [`renumber_channel_index_ranks`].
pub fn assign_channel_index_ranks(
    ids: &[&str],
    stored: &HashMap<&str, Option<f64>>,
    anchor: RankAnchor,
) -> Option<Vec<Option<f64>>> {
    let mut ranks: Vec<Option<f64>> = ids
        .iter()
        .map(|id| stored.get(id).copied().flatten())
        .collect();
    if anchor == RankAnchor::Unordered {
        return Some(ranks);
    }

    let stored_ranks: Vec<f64> = stored.values().filter_map(|rank| *rank).collect();
    let highest = stored_ranks
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let lowest = stored_ranks.iter().copied().fold(f64::INFINITY, f64::min);
    let known: Vec<usize> = ranks
        .iter()
        .enumerate()
        .filter_map(|(index, rank)| rank.map(|_| index))
        .collect();
    // The next stored rank above or below one, to fit items between them.
    let above = |rank: f64| {
        stored_ranks
            .iter()
            .copied()
            .filter(|other| *other > rank)
            .min_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal))
    };
    let below = |rank: f64| {
        stored_ranks
            .iter()
            .copied()
            .filter(|other| *other < rank)
            .max_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal))
    };

    if known.is_empty() {
        if anchor == RankAnchor::Top {
            let top = if stored_ranks.is_empty() {
                0.0
            } else {
                highest
            };
            return Some(
                ids.iter()
                    .enumerate()
                    .map(|(index, _)| Some(top + (ids.len() - index) as f64))
                    .collect(),
            );
        }
        let bottom = if stored_ranks.is_empty() { 0.0 } else { lowest };
        return Some(
            ids.iter()
                .enumerate()
                .map(|(index, _)| Some(bottom - 1.0 - index as f64))
                .collect(),
        );
    }

    let mut smallest_gap = f64::INFINITY;
    let first = known[0];
    let first_rank = ranks[first].unwrap();
    if first > 0 {
        let ceiling = if anchor == RankAnchor::Top {
            None
        } else {
            above(first_rank)
        };
        if let Some(ceiling) = ceiling {
            smallest_gap = smallest_gap.min((ceiling - first_rank) / (first + 1) as f64);
        }
        for (index, rank) in ranks.iter_mut().enumerate().take(first) {
            *rank = Some(match ceiling {
                None => first_rank.max(highest) + (first - index) as f64,
                Some(ceiling) => {
                    first_rank
                        + (ceiling - first_rank) * (first - index) as f64 / (first + 1) as f64
                }
            });
        }
    }

    for pair in known.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let high = ranks[start].unwrap();
        // Items that YouTube moved keep their ranks; the ones between follow the first.
        let low = if ranks[end].unwrap() < high {
            ranks[end].unwrap()
        } else {
            high - 1.0
        };
        if end - start > 1 {
            smallest_gap = smallest_gap.min((high - low) / (end - start) as f64);
        }
        for (index, rank) in ranks.iter_mut().enumerate().take(end).skip(start + 1) {
            *rank = Some(high - (high - low) * (index - start) as f64 / (end - start) as f64);
        }
    }

    let last = *known.last().unwrap();
    let last_rank = ranks[last].unwrap();
    let count = ids.len() - 1 - last;
    if count > 0 {
        let floor = if anchor == RankAnchor::Bottom {
            None
        } else {
            below(last_rank)
        };
        if let Some(floor) = floor {
            smallest_gap = smallest_gap.min((last_rank - floor) / (count + 1) as f64);
        }
        for (index, rank) in ranks.iter_mut().enumerate().skip(last + 1) {
            *rank = Some(match floor {
                None => last_rank.min(lowest) - (index - last) as f64,
                Some(floor) => {
                    last_rank - (last_rank - floor) * (index - last) as f64 / (count + 1) as f64
                }
            });
        }
    }
    if smallest_gap < MIN_RANK_GAP {
        None
    } else {
        Some(ranks)
    }
}

/// Spreads the stored ranks of a tab one apart again, in the same order,
/// for when pages placed between the same two items used up the room
/// between them. Unranked items keep `None`; the returned pairs are in
/// the input's order, as the JS `Map` copy is.
pub fn renumber_channel_index_ranks<'a>(
    stored: &[(&'a str, Option<f64>)],
) -> Vec<(&'a str, Option<f64>)> {
    let mut ranked: Vec<(usize, f64)> = stored
        .iter()
        .enumerate()
        .filter_map(|(index, (_, rank))| rank.map(|rank| (index, rank)))
        .collect();
    // JS sort is stable, and so is this one.
    ranked.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal));
    let mut renumbered: Vec<(&str, Option<f64>)> = stored.to_vec();
    for (new_rank, (index, _)) in ranked.into_iter().enumerate() {
        renumbered[index].1 = Some(new_rank as f64);
    }
    renumbered
}

/// One part of a tab write, see [`split_channel_index_tab_write`].
#[derive(Clone, Debug, PartialEq)]
pub struct TabWritePart<T> {
    pub items: Vec<T>,
    pub anchor: RankAnchor,
    pub complete: bool,
    /// The shared batch ID and part number; absent for a single write.
    pub batch: Option<(String, usize)>,
}

/// Splits the write of a tab's newest-first list into ones the main
/// process accepts. Each later part starts with the last item of the
/// part before it, which places the part's other items. The parts share
/// a batch ID, and only the last part of a complete list removes stored
/// items: those no part saved.
pub fn split_channel_index_tab_write<T: Clone>(
    items: &[T],
    anchor: RankAnchor,
    complete: bool,
    batch: &str,
) -> Vec<TabWritePart<T>> {
    if items.len() <= MAX_ITEMS_PER_WRITE {
        return vec![TabWritePart {
            items: items.to_vec(),
            anchor,
            complete,
            batch: None,
        }];
    }
    // A list placed below the stored items is saved from its oldest end.
    let from_oldest = anchor == RankAnchor::Bottom;
    let ordered: Vec<T> = if from_oldest {
        items.iter().rev().cloned().collect()
    } else {
        items.to_vec()
    };
    let mut parts = Vec::new();
    let mut start = 0;
    while start == 0 || start + 1 < ordered.len() {
        let end = (start + MAX_ITEMS_PER_WRITE).min(ordered.len());
        let part = &ordered[start..end];
        let part_items: Vec<T> = if from_oldest {
            part.iter().rev().cloned().collect()
        } else {
            part.to_vec()
        };
        let part_number = parts.len();
        parts.push(TabWritePart {
            items: part_items,
            anchor,
            complete: false,
            batch: Some((batch.to_string(), part_number)),
        });
        start += MAX_ITEMS_PER_WRITE - 1;
    }
    parts.last_mut().unwrap().complete = complete;
    parts
}

/// A stored item for [`latest_channel_index_upload`].
#[derive(Clone, Copy)]
pub struct DatedDoc {
    pub published: Option<f64>,
    pub is_upcoming: bool,
}

/// When the newest of the items that were already published came out,
/// which leaves out upcoming streams and premieres.
pub fn latest_channel_index_upload(docs: &[DatedDoc], now: f64) -> Option<f64> {
    let mut latest: Option<f64> = None;
    for doc in docs {
        let Some(published) = doc.published else {
            continue;
        };
        if published > now || doc.is_upcoming {
            continue;
        }
        if latest.is_none_or(|latest| published > latest) {
            latest = Some(published);
        }
    }
    latest
}

/// The ordering fields of an indexed item.
#[derive(Clone, Copy, Default)]
pub struct OrderFields<'a> {
    pub rank: Option<f64>,
    pub published: Option<f64>,
    pub tab: Option<&'a str>,
    pub channel_id: Option<&'a str>,
}

fn descending(a: f64, b: f64) -> Ordering {
    // JS returns the difference; a NaN difference sorts as equal.
    b.partial_cmp(&a).unwrap_or(Ordering::Equal)
}

/// Orders the items of one tab newest first, by rank, then those
/// without a place in it, such as from lists sorted by popularity, by date.
pub fn compare_channel_index_items(first: &OrderFields<'_>, second: &OrderFields<'_>) -> Ordering {
    match (first.rank, second.rank) {
        (Some(a), Some(b)) => descending(a, b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => compare_channel_index_search_results(first, second),
    }
}

/// Orders items of any tabs newest first, by date, then undated ones.
/// Ranks only order items of the same tab and date, as mixing them with
/// dates would not give one order.
pub fn compare_channel_index_search_results(
    first: &OrderFields<'_>,
    second: &OrderFields<'_>,
) -> Ordering {
    if first.published != second.published {
        return match (first.published, second.published) {
            (None, _) => Ordering::Greater,
            (_, None) => Ordering::Less,
            (Some(a), Some(b)) => descending(a, b),
        };
    }
    let first_group = format!(
        "{}:{}",
        first.channel_id.unwrap_or(""),
        first.tab.unwrap_or("")
    );
    let second_group = format!(
        "{}:{}",
        second.channel_id.unwrap_or(""),
        second.tab.unwrap_or("")
    );
    if first_group != second_group {
        return first_group.cmp(&second_group);
    }
    match (first.rank, second.rank) {
        (a, b) if a == b => Ordering::Equal,
        (None, _) => Ordering::Greater,
        (_, None) => Ordering::Less,
        (Some(a), Some(b)) => descending(a, b),
    }
}

/// Whether a channel's saved video tabs hold every video, so that videos
/// only its playlists list are unlisted. `tabs` is the channel's saved
/// tab list (`None` when it is missing or not an array) and `complete`
/// reports the truthiness of `complete[tab]` per tab.
pub fn has_complete_channel_index_videos(
    tabs: Option<&[&str]>,
    complete: impl Fn(&str) -> bool,
) -> bool {
    match tabs {
        Some(tabs) => CHANNEL_INDEX_VIDEO_TABS
            .iter()
            .all(|tab| !tabs.contains(tab) || complete(tab)),
        None => false,
    }
}

/// A playlist video as the index keeps it; `item` is the video as lists
/// show it, carried through untouched.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistVideo<T> {
    pub video_id: String,
    pub title: String,
    pub author_id: Option<String>,
    pub is_members_only: bool,
    pub is_short: bool,
    pub item: T,
}

/// A playlist as the index keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexedPlaylist<T> {
    pub playlist_id: String,
    pub channel_id: Option<String>,
    pub complete: bool,
    pub listed_count: Option<f64>,
    pub saved_at: f64,
    pub videos: Vec<PlaylistVideo<T>>,
}

/// The videos of a channel that its playlists contain but none of its
/// video tabs, which are unlisted when the tabs hold every video. The
/// first occurrence of a video wins, in playlist order.
pub fn find_unlisted_videos<'a, T>(
    channel_id: &str,
    playlists: &'a [IndexedPlaylist<T>],
    listed_video_ids: &HashSet<&str>,
) -> Vec<&'a T> {
    let mut found: Vec<&T> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for playlist in playlists {
        for video in &playlist.videos {
            if video.author_id.as_deref() == Some(channel_id)
                && !listed_video_ids.contains(video.video_id.as_str())
                && seen.insert(video.video_id.as_str())
            {
                found.push(&video.item);
            }
        }
    }
    found
}

/// A video as lists show it, before [`channel_index_playlist_videos`].
/// Non-string fields are `None`; the flags are the `=== true` results.
#[derive(Clone, Copy)]
pub struct PlaylistVideoInput<'a, T> {
    pub video_id: Option<&'a str>,
    pub title: Option<&'a str>,
    pub author_id: Option<&'a str>,
    pub is_members_only: bool,
    pub is_short: bool,
    pub item: T,
}

/// A playlist's videos as the index keeps them. Videos without a valid
/// ID (including a missing video, which the caller passes with a `None`
/// ID) are dropped.
pub fn channel_index_playlist_videos<T>(
    videos: Vec<PlaylistVideoInput<'_, T>>,
) -> Vec<PlaylistVideo<T>> {
    videos
        .into_iter()
        .filter(|video| is_channel_index_id(video.video_id))
        .map(|video| PlaylistVideo {
            video_id: video.video_id.unwrap().to_string(),
            title: video.title.unwrap_or("").to_string(),
            author_id: video.author_id.map(str::to_string),
            is_members_only: video.is_members_only,
            is_short: video.is_short,
            item: video.item,
        })
        .collect()
}

/// How many videos of a playlist the index holds, and how many are members-only.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistCounts {
    pub playlist_id: String,
    pub complete: bool,
    pub saved_at: f64,
    pub listed_count: Option<f64>,
    pub total: usize,
    pub members_only: usize,
}

pub fn count_channel_index_playlist<T>(playlist: &IndexedPlaylist<T>) -> PlaylistCounts {
    PlaylistCounts {
        playlist_id: playlist.playlist_id.clone(),
        complete: playlist.complete,
        saved_at: playlist.saved_at,
        listed_count: playlist.listed_count,
        total: playlist.videos.len(),
        members_only: playlist
            .videos
            .iter()
            .filter(|video| video.is_members_only)
            .count(),
    }
}

/// What a playlist shows of its videos, when the index holds all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaylistSummary {
    pub video_count: usize,
    pub only_members_only: bool,
}

pub fn channel_index_playlist_summary(
    counts: Option<&PlaylistCounts>,
    hide_members_only: bool,
) -> Option<PlaylistSummary> {
    let counts = counts.filter(|counts| counts.complete)?;
    Some(PlaylistSummary {
        video_count: if hide_members_only {
            counts.total - counts.members_only
        } else {
            counts.total
        },
        only_members_only: counts.members_only > 0 && counts.members_only == counts.total,
    })
}

/// A tab write as a window sends it, for [`is_channel_index_tab_write`].
/// `anchor` is `None` for an anchor that is none of top/bottom/null;
/// `batch`/`part` outer `None` is a missing field, inner `None` a null
/// or non-string/non-number value.
#[derive(Clone, Copy)]
pub struct TabWriteCheck<'a> {
    pub is_record: bool,
    pub channel_id: Option<&'a str>,
    pub tab: Option<&'a str>,
    pub items_len: Option<usize>,
    pub items_all_records: bool,
    pub anchor: Option<RankAnchor>,
    pub complete_is_boolean: bool,
    pub batch: Option<Option<&'a str>>,
    pub part: Option<Option<f64>>,
}

/// Checks a write that a window sends to the main process.
pub fn is_channel_index_tab_write(data: &TabWriteCheck<'_>) -> bool {
    data.is_record
        && is_channel_index_id(data.channel_id)
        && data
            .tab
            .is_some_and(|tab| CHANNEL_INDEX_TABS.contains(&tab))
        && data.items_len.is_some_and(|len| len <= MAX_ITEMS_PER_WRITE)
        && data.items_all_records
        && data.anchor.is_some()
        && data.complete_is_boolean
        && match data.batch {
            None => true,
            Some(batch) => is_channel_index_id(batch),
        }
        && match data.part {
            None => true,
            Some(Some(part)) => {
                part.is_finite()
                    && part.fract() == 0.0
                    && part.abs() <= 9_007_199_254_740_991.0
                    && part >= 0.0
            }
            Some(None) => false,
        }
}

/// A playlist write as a window sends it. `channel_id` is `None` for a
/// missing/non-string value and `Some(None)` for an explicit null;
/// `listed_count` outer `None` is missing, inner `None` is null, and a
/// non-number is `Some(Some(NaN))` so the finite check rejects it.
#[derive(Clone, Copy)]
pub struct PlaylistWriteCheck<'a> {
    pub is_record: bool,
    pub playlist_id: Option<&'a str>,
    pub listed_count: Option<Option<f64>>,
    pub channel_id: Option<Option<&'a str>>,
    pub videos_len: Option<usize>,
    pub videos_all_records: bool,
    pub complete_is_boolean: bool,
}

pub fn is_channel_index_playlist_write(data: &PlaylistWriteCheck<'_>) -> bool {
    data.is_record
        && is_channel_index_id(data.playlist_id)
        && match data.listed_count {
            None | Some(None) => true,
            Some(Some(count)) => count.is_finite(),
        }
        && match data.channel_id {
            Some(None) => true,
            Some(Some(channel_id)) => is_channel_index_id(Some(channel_id)),
            None => false,
        }
        && data
            .videos_len
            .is_some_and(|len| len <= MAX_ITEMS_PER_WRITE)
        && data.videos_all_records
        && data.complete_is_boolean
}

/// A channel write: a record with a valid channel ID. The rest of the
/// record is carried by the caller.
pub fn is_channel_index_channel_write(is_record: bool, channel_id: Option<&str>) -> bool {
    is_record && is_channel_index_id(channel_id)
}

/// A list of IDs from a window; `None` when it is not an array. A
/// non-string entry is a `None` entry.
pub fn is_channel_index_id_list(ids: Option<&[Option<&str>]>) -> bool {
    match ids {
        Some(ids) => {
            ids.len() <= MAX_ITEMS_PER_WRITE && ids.iter().all(|id| is_channel_index_id(*id))
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored<'a>(pairs: &[(&'a str, Option<f64>)]) -> HashMap<&'a str, Option<f64>> {
        pairs.iter().copied().collect()
    }

    #[test]
    fn ids_and_document_ids() {
        assert!(is_channel_index_id(Some("UCchannel-1_x")));
        assert!(!is_channel_index_id(Some("")));
        assert!(!is_channel_index_id(Some("../x")));
        assert!(!is_channel_index_id(Some("a b")));
        assert!(!is_channel_index_id(Some(&"a".repeat(129))));
        assert!(is_channel_index_id(Some(&"a".repeat(128))));
        assert!(!is_channel_index_id(None));
        assert_eq!(channel_document_id("UC1"), "c:UC1");
        assert_eq!(item_document_id("videos", "UC1", "v1"), "i:videos:UC1:v1");
        assert_eq!(playlist_document_id("PL1"), "p:PL1");
        // First non-nullish field wins, even when it is invalid.
        assert_eq!(
            channel_index_item_id(Some(ItemIds {
                video_id: Some("v1"),
                playlist_id: Some("PL1"),
                post_id: None,
            })),
            Some("v1")
        );
        assert_eq!(
            channel_index_item_id(Some(ItemIds {
                video_id: Some("../x"),
                playlist_id: Some("PL1"),
                post_id: None,
            })),
            None
        );
        assert_eq!(channel_index_item_id(None), None);
    }

    #[test]
    fn titles_dates_and_live_state() {
        assert_eq!(
            channel_index_item_title(Some("Title"), Some("post")),
            "Title"
        );
        assert_eq!(
            channel_index_item_title(None, Some("<p>Hello &amp;lt; <b>world</b></p>\n again")),
            "Hello &lt; world again"
        );
        assert_eq!(
            channel_index_item_title(None, Some("a < b &unknown; &#39;x&#39;")),
            "a < b &unknown; 'x'"
        );
        assert_eq!(channel_index_item_title(None, None), "");
        assert_eq!(
            channel_index_item_published(PublishedValue::Milliseconds(Some(123.0))),
            Some(123.0)
        );
        assert_eq!(
            channel_index_item_published(PublishedValue::Milliseconds(Some(0.0))),
            None
        );
        assert_eq!(
            channel_index_item_published(PublishedValue::Milliseconds(Some(-5.0))),
            None
        );
        assert_eq!(
            channel_index_item_published(PublishedValue::Milliseconds(None)),
            None
        );
        assert_eq!(channel_index_item_published(PublishedValue::Other), None);
        assert_eq!(channel_index_item_published(PublishedValue::Missing), None);
        assert_eq!(
            channel_index_live_state(false, true, true, Some(42.0)),
            LiveState {
                is_live: true,
                is_upcoming: true,
                premiere_timestamp: Some(42.0),
            }
        );
    }

    #[test]
    fn ranks_keep_a_tab_in_order() {
        // Mirrors the JS rank test.
        let top = assign_channel_index_ranks(&["c", "b", "a"], &stored(&[]), RankAnchor::Top);
        assert_eq!(top, Some(vec![Some(3.0), Some(2.0), Some(1.0)]));
        let saved = stored(&[("c", Some(3.0)), ("b", Some(2.0)), ("a", Some(1.0))]);
        let refresh =
            assign_channel_index_ranks(&["e", "d", "c", "b"], &saved, RankAnchor::Top).unwrap();
        assert_eq!(&refresh[..2], &[Some(5.0), Some(4.0)]);
        let page = assign_channel_index_ranks(
            &["b", "x", "y"],
            &stored(&[("b", Some(2.0)), ("a", Some(1.0))]),
            RankAnchor::Top,
        )
        .unwrap();
        assert!(page[1].unwrap() < 2.0 && page[1].unwrap() > 1.0);
        assert!(page[2].unwrap() < page[1].unwrap() && page[2].unwrap() > 1.0);
        assert_eq!(
            assign_channel_index_ranks(&["n", "o"], &saved, RankAnchor::Bottom),
            Some(vec![Some(0.0), Some(-1.0)])
        );
        assert_eq!(
            assign_channel_index_ranks(&["p", "c"], &saved, RankAnchor::Unordered),
            Some(vec![None, Some(3.0)])
        );
        // Between two known items, and before the first from the bottom.
        let between =
            assign_channel_index_ranks(&["c", "x", "a"], &saved, RankAnchor::Top).unwrap();
        assert_eq!(between[1], Some(2.0));
        let before = assign_channel_index_ranks(
            &["x", "a"],
            &stored(&[("b", Some(2.0)), ("a", Some(1.0))]),
            RankAnchor::Bottom,
        )
        .unwrap();
        assert_eq!(before[0], Some(1.5));
        // No room left between neighbors: renumber instead.
        let tight = stored(&[("c", Some(1.0)), ("a", Some(1.0 - 1e-9))]);
        assert_eq!(
            assign_channel_index_ranks(&["c", "x", "a"], &tight, RankAnchor::Top),
            None
        );
        assert_eq!(
            renumber_channel_index_ranks(&[("c", Some(3.0)), ("x", None), ("a", Some(1.0))]),
            vec![("c", Some(1.0)), ("x", None), ("a", Some(0.0))]
        );
    }

    #[test]
    fn split_writes_overlap_and_only_the_last_is_complete() {
        let small = split_channel_index_tab_write(&[1, 2], RankAnchor::Top, true, "batch");
        assert_eq!(small.len(), 1);
        assert_eq!(small[0].batch, None);
        assert!(small[0].complete);

        let ids: Vec<usize> = (0..20_005).collect();
        let parts = split_channel_index_tab_write(&ids, RankAnchor::Top, true, "first");
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].items.len(), 20_000);
        assert_eq!(parts[1].items.first(), parts[0].items.last());
        assert_eq!(parts[1].items.len(), 6);
        assert_eq!(
            parts.iter().map(|part| part.complete).collect::<Vec<_>>(),
            vec![false, true]
        );
        assert_eq!(parts[1].batch, Some(("first".to_string(), 1)));

        // From the oldest end, parts are reversed back to newest-first:
        // the first part holds the oldest 20,000, the second overlaps it
        // by its newest item and adds the five newer ones.
        let bottom = split_channel_index_tab_write(&ids, RankAnchor::Bottom, false, "b");
        assert_eq!(bottom[0].items.first(), Some(&5));
        assert_eq!(bottom[0].items.last(), Some(&20_004));
        assert_eq!(bottom[1].items, vec![0, 1, 2, 3, 4, 5]);
        assert!(!bottom[1].complete);

        let three: Vec<usize> = (0..40_000).collect();
        assert_eq!(
            split_channel_index_tab_write(&three, RankAnchor::Top, true, "batch").len(),
            3
        );
    }

    #[test]
    fn ordering_has_one_result_whatever_the_input_order() {
        let undated = OrderFields {
            rank: Some(2.0),
            published: None,
            tab: Some("videos"),
            ..Default::default()
        };
        let ranked = OrderFields {
            rank: Some(1.0),
            published: Some(30.0),
            tab: Some("videos"),
            ..Default::default()
        };
        let live = OrderFields {
            rank: Some(5.0),
            published: Some(20.0),
            tab: Some("live"),
            ..Default::default()
        };
        for input in [
            [undated, ranked, live],
            [live, undated, ranked],
            [ranked, live, undated],
        ] {
            let mut sorted = input;
            sorted.sort_by(compare_channel_index_search_results);
            assert_eq!(
                sorted.map(|doc| doc.published),
                [Some(30.0), Some(20.0), None]
            );
        }
        let unplaced = OrderFields {
            rank: None,
            published: Some(20.0),
            tab: Some("videos"),
            ..Default::default()
        };
        let mut tab = [unplaced, undated, ranked];
        tab.sort_by(compare_channel_index_items);
        assert_eq!(tab.map(|doc| doc.rank), [Some(2.0), Some(1.0), None]);
    }

    #[test]
    fn latest_upload_unlisted_and_playlist_counts() {
        let docs = [
            DatedDoc {
                published: Some(10.0),
                is_upcoming: false,
            },
            DatedDoc {
                published: Some(30.0),
                is_upcoming: true,
            },
            DatedDoc {
                published: Some(50.0),
                is_upcoming: false,
            },
            DatedDoc {
                published: None,
                is_upcoming: false,
            },
            DatedDoc {
                published: Some(20.0),
                is_upcoming: false,
            },
        ];
        assert_eq!(latest_channel_index_upload(&docs, 40.0), Some(20.0));
        assert_eq!(latest_channel_index_upload(&[], 40.0), None);

        assert!(has_complete_channel_index_videos(
            Some(&["videos", "playlists"]),
            |tab| tab == "videos"
        ));
        assert!(!has_complete_channel_index_videos(
            Some(&["videos", "shorts"]),
            |tab| tab == "videos"
        ));
        assert!(!has_complete_channel_index_videos(None, |_| true));

        let videos = channel_index_playlist_videos(vec![
            PlaylistVideoInput {
                video_id: Some("listed"),
                title: Some("Listed"),
                author_id: Some("UCchannel"),
                is_members_only: false,
                is_short: false,
                item: "listed",
            },
            PlaylistVideoInput {
                video_id: Some("unlisted"),
                title: None,
                author_id: Some("UCchannel"),
                is_members_only: true,
                is_short: true,
                item: "unlisted",
            },
            PlaylistVideoInput {
                video_id: Some("unlisted"),
                title: None,
                author_id: Some("UCchannel"),
                is_members_only: false,
                is_short: false,
                item: "duplicate",
            },
            PlaylistVideoInput {
                video_id: None,
                title: None,
                author_id: None,
                is_members_only: false,
                is_short: false,
                item: "dropped",
            },
        ]);
        assert_eq!(videos.len(), 3);
        assert_eq!(videos[1].title, "");
        let playlist = IndexedPlaylist {
            playlist_id: "PL1".to_string(),
            channel_id: Some("UCchannel".to_string()),
            complete: true,
            listed_count: Some(3.0),
            saved_at: 7.0,
            videos,
        };
        let listed: HashSet<&str> = ["listed"].into_iter().collect();
        assert_eq!(
            find_unlisted_videos("UCchannel", std::slice::from_ref(&playlist), &listed),
            vec![&"unlisted"]
        );
        let counts = count_channel_index_playlist(&playlist);
        assert_eq!(
            counts,
            PlaylistCounts {
                playlist_id: "PL1".to_string(),
                complete: true,
                saved_at: 7.0,
                listed_count: Some(3.0),
                total: 3,
                members_only: 1,
            }
        );
        assert_eq!(
            channel_index_playlist_summary(Some(&counts), true),
            Some(PlaylistSummary {
                video_count: 2,
                only_members_only: false,
            })
        );
        let mut incomplete = counts.clone();
        incomplete.complete = false;
        assert_eq!(
            channel_index_playlist_summary(Some(&incomplete), true),
            None
        );
        assert_eq!(channel_index_playlist_summary(None, false), None);
    }

    #[test]
    fn writes_from_windows_are_checked() {
        let valid = TabWriteCheck {
            is_record: true,
            channel_id: Some("UCchannel"),
            tab: Some("videos"),
            items_len: Some(1),
            items_all_records: true,
            anchor: Some(RankAnchor::Top),
            complete_is_boolean: true,
            batch: None,
            part: None,
        };
        assert!(is_channel_index_tab_write(&valid));
        assert!(!is_channel_index_tab_write(&TabWriteCheck {
            channel_id: Some("../x"),
            ..valid
        }));
        assert!(!is_channel_index_tab_write(&TabWriteCheck {
            tab: Some("home"),
            ..valid
        }));
        assert!(!is_channel_index_tab_write(&TabWriteCheck {
            batch: Some(Some("../x")),
            ..valid
        }));
        assert!(!is_channel_index_tab_write(&TabWriteCheck {
            part: Some(Some(-1.0)),
            ..valid
        }));
        assert!(!is_channel_index_tab_write(&TabWriteCheck {
            part: Some(Some(1.5)),
            ..valid
        }));
        assert!(is_channel_index_tab_write(&TabWriteCheck {
            batch: Some(Some("batch-1")),
            part: Some(Some(2.0)),
            ..valid
        }));

        let playlist = PlaylistWriteCheck {
            is_record: true,
            playlist_id: Some("PL1"),
            listed_count: None,
            channel_id: Some(None),
            videos_len: Some(1),
            videos_all_records: false,
            complete_is_boolean: true,
        };
        assert!(!is_channel_index_playlist_write(&playlist));
        assert!(is_channel_index_playlist_write(&PlaylistWriteCheck {
            videos_all_records: true,
            listed_count: Some(Some(3.0)),
            ..playlist
        }));
        assert!(!is_channel_index_playlist_write(&PlaylistWriteCheck {
            videos_all_records: true,
            listed_count: Some(Some(f64::NAN)),
            ..playlist
        }));
        assert!(is_channel_index_channel_write(true, Some("UC1")));
        assert!(!is_channel_index_channel_write(false, Some("UC1")));
        assert!(is_channel_index_id_list(Some(&[Some("a"), Some("b-1")])));
        assert!(!is_channel_index_id_list(Some(&[Some("a"), None])));
        assert!(!is_channel_index_id_list(None));
    }
}
