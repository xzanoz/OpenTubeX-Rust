//! Port of the pure decisions in
//! `src/renderer/helpers/commandPaletteVideos.js`: which local videos are
//! indexed under which keys and sections, how a match becomes a palette
//! command and a playback route, the field weighting of a search, and
//! which store changes invalidate the index.
//!
//! Caller boundary: the generators, the Vuex-shaped context, playback
//! callbacks, text normalization and fuzzy scoring (`commandPalette.js` /
//! `textSearch.js`, ported as their own modules), cooperative scheduling,
//! and the download eligibility/title helpers (`downloadPlayback.js`) and
//! external-media ID parsing (`externalMediaHistory.js`) stay with the
//! caller. It enumerates entries in the order fixed here, supplies the
//! already-computed eligibility, titles, external IDs and field scores,
//! and runs the callbacks. The weight constants are copied from
//! `commandPalette.js` so this module stands alone. Loosely typed JS
//! values arrive as [`Field`], which keeps strict `!==` semantics.
//!
//! The unit tests mirror the decision-level cases of
//! `tests/unit/command-palette-videos.test.mjs`; the ranking sweeps there
//! exercise the scorer, which is the caller's module.

/// Videos scored between cooperative yields (`VIDEOS_PER_STEP`).
pub const VIDEOS_PER_STEP: usize = 32;
/// Weight added to source, author and ID matches (`ALIAS_WEIGHT`).
pub const ALIAS_WEIGHT: f64 = 3.0;
/// Weight added to group matches (`GROUP_WEIGHT`).
pub const GROUP_WEIGHT: f64 = 6.0;
/// Penalty every local-video match carries (`SEARCH_ONLY_PENALTY`).
pub const SEARCH_ONLY_PENALTY: f64 = 20.0;
/// Most local videos one search returns (`MAX_VIDEO_MATCHES`).
pub const MAX_VIDEO_MATCHES: usize = 50;

/// A loosely typed JS value, for strict-inequality comparisons. `Missing`
/// is `undefined` (an absent property or a nullish `retryPayload` chain);
/// it is not equal to any present value, including an empty string.
#[derive(Clone, Copy, Debug, Default)]
pub enum Field<'a> {
    #[default]
    Missing,
    Str(&'a str),
    Num(f64),
    Bool(bool),
}

impl Field<'_> {
    /// JS `===`: no coercion, and `NaN` is unequal to itself.
    pub fn strict_eq(self, other: Field<'_>) -> bool {
        match (self, other) {
            (Field::Missing, Field::Missing) => true,
            (Field::Str(a), Field::Str(b)) => a == b,
            (Field::Num(a), Field::Num(b)) => a == b,
            (Field::Bool(a), Field::Bool(b)) => a == b,
            _ => false,
        }
    }
}

/// Whether an entry is indexed at all: `video?.videoId` must be truthy,
/// so a missing video or a missing or empty ID is skipped.
pub fn is_indexed(video_id: Option<&str>) -> bool {
    matches!(video_id, Some(id) if !id.is_empty())
}

/// The label a video is searched and shown by: `video.title ||
/// video.videoId`, so an empty title falls back to the ID.
pub fn video_label<'a>(title: Option<&'a str>, video_id: &'a str) -> &'a str {
    match title {
        Some(title) if !title.is_empty() => title,
        _ => video_id,
    }
}

/// The author a video is searched and shown by: `video.author ||
/// video.channelName || ''`.
pub fn video_author<'a>(author: Option<&'a str>, channel_name: Option<&'a str>) -> &'a str {
    match author {
        Some(author) if !author.is_empty() => author,
        _ => match channel_name {
            Some(name) if !name.is_empty() => name,
            _ => "",
        },
    }
}

/// The command ID of a match: `videos.local.${part}.${position}`.
pub fn local_video_command_id(part: usize, position: usize) -> String {
    format!("videos.local.{part}.{position}")
}

/// The detail line of a command: `[section.source, author]` with falsy
/// parts dropped, joined by ` · `. A listed subscription video has an
/// empty source, so its detail is empty when it has no author either.
pub fn command_detail(source: &str, author: &str) -> String {
    let parts: Vec<&str> = [source, author]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    parts.join(" · ")
}

/// The aliases of a command, kept even when empty:
/// `[section.source, author, video.videoId]`.
pub fn command_aliases<'a>(source: &'a str, author: &'a str, video_id: &'a str) -> [&'a str; 3] {
    [source, author, video_id]
}

/// The section source of a playlist's videos:
/// `${sources.playlists}: ${playlist.playlistName}`.
pub fn playlist_source(playlists_label: &str, playlist_name: &str) -> String {
    format!("{playlists_label}: {playlist_name}")
}

/// The section source of a subscription video: listed videos have no
/// source, unlisted ones use the caller's unlisted label.
pub fn subscription_source(unlisted: bool, unlisted_label: &str) -> &str {
    if unlisted {
        unlisted_label
    } else {
        ""
    }
}

/// Icons of the library and subscription sections, in enumeration order:
/// history, playlists, downloads, queue, subscriptions.
pub const SECTION_ICONS: [[&str; 2]; 5] = [
    ["fas", "clock-rotate-left"],
    ["far", "bookmark"],
    ["fas", "download"],
    ["fas", "queue"],
    ["fas", "subscriptions"],
];

/// Identity of a history entry across scans: `history:${videoId}`.
pub fn history_key(video_id: &str) -> String {
    format!("history:{video_id}")
}

/// Identity of a playlist entry: `playlist:${_id}:${playlistItemId ??
/// videoId}`. Only a missing item ID falls back; an empty one is kept.
pub fn playlist_key(playlist_id: &str, playlist_item_id: Option<&str>, video_id: &str) -> String {
    format!(
        "playlist:{playlist_id}:{}",
        playlist_item_id.unwrap_or(video_id)
    )
}

/// Identity of a download entry: `download:${id}:${file.path ?? videoId}`.
/// The caller stringifies the numeric download ID as JS template
/// interpolation would.
pub fn download_key(download_id: &str, file_path: Option<&str>, video_id: &str) -> String {
    format!("download:{download_id}:{}", file_path.unwrap_or(video_id))
}

/// Identity of a queue entry: `queue:${queueItemId ?? videoId}`. The
/// caller stringifies a numeric queue item ID.
pub fn queue_key(queue_item_id: Option<&str>, video_id: &str) -> String {
    format!("queue:{}", queue_item_id.unwrap_or(video_id))
}

/// Identity of a subscription entry: `subscription:${videoId}`.
pub fn subscription_key(video_id: &str) -> String {
    format!("subscription:{video_id}")
}

/// The ID a downloaded file is indexed under, or `None` to skip the file
/// (`if (!videoId) continue`). External media is known by its address,
/// which the caller parsed with `getExternalMediaHistoryId` (`None` when
/// that returned `null`); on iOS a file without a video ID falls back to
/// its path (`file.videoId || file.path`), elsewhere it is skipped. The
/// caller has already applied the playback-supported and
/// plays-this-file filters.
pub fn download_video_id<'a>(
    is_external: bool,
    external_history_id: Option<&'a str>,
    is_ios: bool,
    file_video_id: Option<&'a str>,
    file_path: Option<&'a str>,
) -> Option<&'a str> {
    let video_id = if is_external {
        external_history_id
    } else if is_ios {
        match file_video_id {
            Some(id) if !id.is_empty() => Some(id),
            _ => file_path,
        }
    } else {
        file_video_id
    };
    video_id.filter(|id| !id.is_empty())
}

/// The author a downloaded file is indexed under:
/// `file.author || download.author`, empty when neither is set.
pub fn download_author<'a>(
    file_author: Option<&'a str>,
    download_author: Option<&'a str>,
) -> &'a str {
    video_author(file_author, download_author)
}

/// A playback route: a path and its ordered query. A repeated query key
/// keeps its first position with the last value, as JS object spread
/// does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoRoute {
    pub path: String,
    pub query: Vec<(String, String)>,
}

fn set_query(query: &mut Vec<(String, String)>, key: &str, value: &str) {
    if let Some(pair) = query.iter_mut().find(|pair| pair.0 == key) {
        pair.1 = value.to_string();
    } else {
        query.push((key.to_string(), value.to_string()));
    }
}

/// JS `encodeURIComponent`: everything but `A-Za-z0-9-_.!~*'()` is
/// percent-encoded as UTF-8 with uppercase hex.
pub fn encode_uri_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// The route playing a video (`videoRoute`). Media of other sites, which
/// the caller recognized with `isExternalMediaHistoryId`, plays on its
/// media page with the address as `url`, and the caller's query spread
/// after it may override that. Other videos play at
/// `/watch/${encodeURIComponent(videoId)}`, with `short` set from the
/// boolean `isShort` when it is one, overriding any caller `short`.
pub fn video_route(
    video_id: &str,
    is_external: bool,
    query: &[(&str, &str)],
    is_short: Option<bool>,
) -> VideoRoute {
    if is_external {
        let mut merged = Vec::new();
        set_query(&mut merged, "url", video_id);
        for (key, value) in query {
            set_query(&mut merged, key, value);
        }
        return VideoRoute {
            path: "/external-media".to_string(),
            query: merged,
        };
    }
    let mut merged = Vec::new();
    for (key, value) in query {
        set_query(&mut merged, key, value);
    }
    if let Some(is_short) = is_short {
        set_query(
            &mut merged,
            "short",
            if is_short { "true" } else { "false" },
        );
    }
    VideoRoute {
        path: format!("/watch/{}", encode_uri_component(video_id)),
        query: merged,
    }
}

/// The query a history video plays with: the saved-playlist fields only
/// when the setting is on and a last-viewed playlist is recorded
/// (`saveVideoHistoryWithLastViewedPlaylist && video.lastViewedPlaylistId`).
/// Missing fields stay missing in the original, which the caller passes
/// as empty strings here only when JS would interpolate `undefined`;
/// typed callers pass the recorded values.
pub fn history_playlist_query<'a>(
    setting_enabled: bool,
    last_viewed_playlist_id: Option<&'a str>,
    last_viewed_playlist_type: &'a str,
    last_viewed_playlist_item_id: &'a str,
) -> Vec<(&'static str, &'a str)> {
    match (setting_enabled, last_viewed_playlist_id) {
        (true, Some(playlist_id)) if !playlist_id.is_empty() => vec![
            ("playlistId", playlist_id),
            ("playlistType", last_viewed_playlist_type),
            ("playlistItemId", last_viewed_playlist_item_id),
        ],
        _ => Vec::new(),
    }
}

/// The query a playlist video plays with: the playlist, its `user` type,
/// and the item ID only when the entry has one
/// (`...(video.playlistItemId ? { playlistItemId } : {})`, so an empty
/// item ID is omitted, unlike in [`playlist_key`]).
pub fn playlist_play_query<'a>(
    playlist_id: &'a str,
    playlist_item_id: Option<&'a str>,
) -> Vec<(&'static str, &'a str)> {
    let mut query = vec![("playlistId", playlist_id), ("playlistType", "user")];
    if let Some(item_id) = playlist_item_id.filter(|id| !id.is_empty()) {
        query.push(("playlistItemId", item_id));
    }
    query
}

/// Whether a search yields to the scheduler before scoring the video at
/// `position`: every [`VIDEOS_PER_STEP`] videos, including position 0,
/// so even an empty index yields once.
pub fn yields_before(position: usize) -> bool {
    position % VIDEOS_PER_STEP == 0
}

/// Whether searching an index must reset it first: its normalized titles
/// belong to another locale (`index.locale !== locale`). A fresh index
/// has no locale, so the first search resets it too.
pub fn locale_reset_needed(index_locale: Option<&str>, locale: &str) -> bool {
    index_locale != Some(locale)
}

/// The best weighted field score of one token (`bestFieldScore`), from
/// the caller's raw scores. A label score at or below [`ALIAS_WEIGHT`]
/// wins outright without consulting the other fields. Otherwise source,
/// author and ID compete at alias weight; a result at or below
/// [`GROUP_WEIGHT`] then stands, else the group competes at group
/// weight. `f64::INFINITY` is the scorer's no-match value and flows
/// through the minimums as in JS.
pub fn best_field_score(label: f64, source: f64, author: f64, identifier: f64, group: f64) -> f64 {
    if label <= ALIAS_WEIGHT {
        return label;
    }
    let score = label
        .min(source + ALIAS_WEIGHT)
        .min(author + ALIAS_WEIGHT)
        .min(identifier + ALIAS_WEIGHT);
    if score <= GROUP_WEIGHT {
        score
    } else {
        score.min(group + GROUP_WEIGHT)
    }
}

/// Whether a scored video is kept as a match: only finite scores are
/// (`Number.isFinite(score)`), so both infinities and `NaN` drop out.
pub fn is_match(score: f64) -> bool {
    score.is_finite()
}

/// The score a kept match is ranked by: `score + SEARCH_ONLY_PENALTY`.
pub fn match_score(score: f64) -> f64 {
    score + SEARCH_ONLY_PENALTY
}

/// The tie-break order of a match: `part * 2 ** 32 + position`, so
/// earlier indexes and videos win ties. JS numbers lose integer
/// precision past 2^53; positions that large cannot occur in a library.
pub fn match_order(part: usize, position: usize) -> f64 {
    part as f64 * 4_294_967_296.0 + position as f64
}

/// Store mutations that change locally searchable video metadata
/// (`LOCAL_VIDEO_MUTATIONS`), in source order.
pub const LOCAL_VIDEO_MUTATIONS: [&str; 25] = [
    "setHistoryCacheSorted",
    "upsertToHistoryCache",
    "removeFromHistoryCacheById",
    "removeMultipleFromHistoryCache",
    "applyHistorySyncChanges",
    "applyPlaylistMetadataRepairs",
    "addPlaylist",
    "addPlaylists",
    "upsertPlaylistToList",
    "addVideo",
    "addVideos",
    "removeAllPlaylists",
    "removeAllVideos",
    "removeVideo",
    "removeVideos",
    "removePlaylist",
    "removePlaylists",
    "setAllPlaylists",
    "upsertYtDlpDownload",
    "removeYtDlpDownload",
    "addVideoToWatchQueue",
    "addVideosToWatchQueue",
    "removeVideoFromWatchQueue",
    "moveVideoInWatchQueue",
    "clearWatchQueue",
];

/// Whether a store mutation changes locally searchable video metadata.
/// Playback progress and download byte counts do not.
pub fn is_local_video_mutation(mutation_type: &str) -> bool {
    LOCAL_VIDEO_MUTATIONS.contains(&mutation_type)
}

/// The searchable fields of one downloaded file.
#[derive(Clone, Copy, Debug, Default)]
pub struct DownloadFileSnapshot<'a> {
    pub video_id: Field<'a>,
    pub title: Field<'a>,
    pub author: Field<'a>,
    pub is_short: Field<'a>,
    pub available: Field<'a>,
    pub extension: Field<'a>,
    pub path: Field<'a>,
}

/// The searchable fields of one download. `files` is `None` when the
/// property is nullish, which the original reads as an empty list.
#[derive(Clone, Copy, Debug, Default)]
pub struct DownloadSnapshot<'a> {
    pub id: Field<'a>,
    pub video_id: Field<'a>,
    pub title: Field<'a>,
    pub author: Field<'a>,
    pub status: Field<'a>,
    pub mode: Field<'a>,
    pub playlist_id: Field<'a>,
    pub playlist_key: Field<'a>,
    pub retry_external_url: Field<'a>,
    pub files: Option<&'a [DownloadFileSnapshot<'a>]>,
}

/// Whether a download update changes what search can find
/// (`hasDownloadSearchChanged`). No previous download always counts as
/// changed. Only the listed fields compare, strictly, so progress and
/// byte-count updates do not invalidate the index; a file list that
/// grows, shrinks, or changes a listed field does.
pub fn has_download_search_changed(
    previous: Option<&DownloadSnapshot<'_>>,
    next: &DownloadSnapshot<'_>,
) -> bool {
    let Some(previous) = previous else {
        return true;
    };
    let fields = [
        (previous.id, next.id),
        (previous.video_id, next.video_id),
        (previous.title, next.title),
        (previous.author, next.author),
        (previous.status, next.status),
        (previous.mode, next.mode),
        (previous.playlist_id, next.playlist_id),
        (previous.playlist_key, next.playlist_key),
        (previous.retry_external_url, next.retry_external_url),
    ];
    if fields.iter().any(|(a, b)| !a.strict_eq(*b)) {
        return true;
    }
    let previous_files = previous.files.unwrap_or(&[]);
    let next_files = next.files.unwrap_or(&[]);
    if previous_files.len() != next_files.len() {
        return true;
    }
    previous_files
        .iter()
        .zip(next_files)
        .any(|(file, next_file)| {
            [
                (file.video_id, next_file.video_id),
                (file.title, next_file.title),
                (file.author, next_file.author),
                (file.is_short, next_file.is_short),
                (file.available, next_file.available),
                (file.extension, next_file.extension),
                (file.path, next_file.path),
            ]
            .iter()
            .any(|(a, b)| !a.strict_eq(*b))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_without_a_truthy_video_id_are_skipped() {
        assert!(is_indexed(Some("local123456")));
        assert!(!is_indexed(Some("")));
        assert!(!is_indexed(None));
    }

    #[test]
    fn label_and_author_fall_back_on_empty_strings() {
        assert_eq!(video_label(Some("Journey"), "id"), "Journey");
        assert_eq!(video_label(Some(""), "id"), "id");
        assert_eq!(video_label(None, "local123456"), "local123456");
        assert_eq!(video_author(Some("North"), Some("Chan")), "North");
        assert_eq!(video_author(Some(""), Some("Chan")), "Chan");
        assert_eq!(video_author(None, None), "");
        assert_eq!(
            download_author(None, Some("South Channel")),
            "South Channel"
        );
        assert_eq!(
            download_author(Some("File Author"), Some("South")),
            "File Author"
        );
    }

    #[test]
    fn command_shape_matches_the_js_test() {
        assert_eq!(local_video_command_id(0, 2), "videos.local.0.2");
        assert_eq!(
            command_detail("History", "North Channel"),
            "History · North Channel"
        );
        assert_eq!(command_detail("Playlists: Travel", ""), "Playlists: Travel");
        assert_eq!(command_detail("", ""), "");
        assert_eq!(
            command_aliases("", "", "https://vimeo.com/123456"),
            ["", "", "https://vimeo.com/123456"]
        );
        assert_eq!(playlist_source("Playlists", "Travel"), "Playlists: Travel");
        assert_eq!(subscription_source(false, "Unlisted"), "");
        assert_eq!(subscription_source(true, "Unlisted"), "Unlisted");
        assert_eq!(SECTION_ICONS[0], ["fas", "clock-rotate-left"]);
        assert_eq!(SECTION_ICONS[4], ["fas", "subscriptions"]);
    }

    #[test]
    fn entry_keys_keep_duplicates_and_empty_item_ids() {
        assert_eq!(history_key("local123456"), "history:local123456");
        assert_eq!(
            playlist_key("playlist-1", Some("first"), "local123456"),
            "playlist:playlist-1:first"
        );
        assert_eq!(
            playlist_key("playlist-1", None, "local123456"),
            "playlist:playlist-1:local123456"
        );
        // `??` keeps an empty string; only nullish falls back.
        assert_eq!(playlist_key("p", Some(""), "v"), "playlist:p:");
        assert_eq!(
            download_key("42", Some("/d/a.mp4"), "v"),
            "download:42:/d/a.mp4"
        );
        assert_eq!(download_key("42", None, "v"), "download:42:v");
        assert_eq!(queue_key(Some("7"), "queued"), "queue:7");
        assert_eq!(queue_key(None, "queued"), "queue:queued");
        assert_eq!(subscription_key("listed"), "subscription:listed");
    }

    #[test]
    fn download_files_are_indexed_by_address_or_ios_path() {
        // External media is known by its address, not the extractor ID.
        assert_eq!(
            download_video_id(
                true,
                Some("https://vimeo.com/123456"),
                false,
                Some("123456"),
                Some("/d/a.mp4")
            ),
            Some("https://vimeo.com/123456")
        );
        // An unparseable external address yields null and is skipped.
        assert_eq!(
            download_video_id(true, None, true, Some("123456"), Some("/d/a.mp4")),
            None
        );
        // iOS native downloads without YouTube IDs use their path.
        assert_eq!(
            download_video_id(
                false,
                None,
                true,
                Some(""),
                Some("/downloads/Native file.mp4")
            ),
            Some("/downloads/Native file.mp4")
        );
        assert_eq!(
            download_video_id(false, None, true, Some("supported"), Some("/d/a.mp4")),
            Some("supported")
        );
        // Elsewhere an empty or missing ID skips the file.
        assert_eq!(
            download_video_id(false, None, false, Some(""), Some("/d/a.mp4")),
            None
        );
        assert_eq!(
            download_video_id(false, None, false, None, Some("/d/a.mp4")),
            None
        );
        assert_eq!(download_video_id(false, None, true, None, None), None);
    }

    #[test]
    fn watch_routes_encode_and_set_short() {
        let route = video_route("local123456", false, &[], Some(false));
        assert_eq!(route.path, "/watch/local123456");
        assert_eq!(route.query, [("short".into(), "false".into())]);
        let route = video_route("queued", false, &[], None);
        assert_eq!(route.query, Vec::<(String, String)>::new());
        assert_eq!(encode_uri_component("a/b?c d"), "a%2Fb%3Fc%20d");
        assert_eq!(encode_uri_component("-_.!~*'()"), "-_.!~*'()");
        assert_eq!(encode_uri_component("é"), "%C3%A9");
        // A boolean isShort overrides a caller short in place.
        let route = video_route("v", false, &[("short", "maybe"), ("t", "3")], Some(true));
        assert_eq!(
            route.query,
            [("short".into(), "true".into()), ("t".into(), "3".into())]
        );
    }

    #[test]
    fn external_routes_spread_the_query_after_the_url() {
        let route = video_route(
            "https://vimeo.com/123456",
            true,
            &[("playlistId", "p1")],
            Some(true),
        );
        assert_eq!(route.path, "/external-media");
        assert_eq!(
            route.query,
            [
                ("url".into(), "https://vimeo.com/123456".into()),
                ("playlistId".into(), "p1".into()),
            ]
        );
        let route = video_route("https://vimeo.com/1", true, &[("url", "other")], None);
        assert_eq!(route.query, [("url".into(), "other".into())]);
    }

    #[test]
    fn history_and_playlist_queries_follow_the_js_test() {
        assert_eq!(
            history_playlist_query(true, Some("playlist-1"), "user", "second"),
            [
                ("playlistId", "playlist-1"),
                ("playlistType", "user"),
                ("playlistItemId", "second"),
            ]
        );
        assert!(history_playlist_query(false, Some("playlist-1"), "user", "x").is_empty());
        assert!(history_playlist_query(true, None, "user", "x").is_empty());
        assert!(history_playlist_query(true, Some(""), "user", "x").is_empty());
        assert_eq!(
            playlist_play_query("playlist-1", Some("second")),
            [
                ("playlistId", "playlist-1"),
                ("playlistType", "user"),
                ("playlistItemId", "second"),
            ]
        );
        assert_eq!(
            playlist_play_query("playlist-1", Some("")),
            [("playlistId", "playlist-1"), ("playlistType", "user")]
        );
        assert_eq!(
            playlist_play_query("playlist-1", None),
            [("playlistId", "playlist-1"), ("playlistType", "user")]
        );
    }

    #[test]
    fn search_yields_resets_and_weights() {
        assert!(yields_before(0));
        assert!(!yields_before(1));
        assert!(yields_before(32));
        assert!(locale_reset_needed(None, "en-US"));
        assert!(!locale_reset_needed(Some("en-US"), "en-US"));
        assert!(locale_reset_needed(Some("en-US"), "tr"));
        // A strong label match never consults the other fields.
        assert_eq!(best_field_score(3.0, 0.0, 0.0, 0.0, 0.0), 3.0);
        assert_eq!(
            best_field_score(
                0.0,
                f64::INFINITY,
                f64::INFINITY,
                f64::INFINITY,
                f64::INFINITY
            ),
            0.0
        );
        // Alias fields compete at +3; the group only past +6.
        assert_eq!(best_field_score(10.0, 1.0, 9.0, 9.0, 0.0), 4.0);
        assert_eq!(best_field_score(10.0, 9.0, 9.0, 9.0, 1.0), 7.0);
        assert_eq!(best_field_score(10.0, 9.0, 9.0, 9.0, 0.0), 6.0);
        assert_eq!(
            best_field_score(
                f64::INFINITY,
                f64::INFINITY,
                f64::INFINITY,
                f64::INFINITY,
                f64::INFINITY
            ),
            f64::INFINITY
        );
        assert!(is_match(0.0));
        assert!(!is_match(f64::INFINITY));
        assert!(!is_match(f64::NAN));
        assert_eq!(match_score(1.5), 21.5);
        assert_eq!(match_order(0, 5), 5.0);
        assert_eq!(match_order(1, 0), 4_294_967_296.0);
        assert!(match_order(1, 0) > match_order(0, 9999));
        assert_eq!(MAX_VIDEO_MATCHES, 50);
    }

    #[test]
    fn only_metadata_mutations_invalidate_the_index() {
        assert!(is_local_video_mutation("setHistoryCacheSorted"));
        assert!(is_local_video_mutation("clearWatchQueue"));
        assert!(is_local_video_mutation("upsertYtDlpDownload"));
        assert!(!is_local_video_mutation("setDownloadProgress"));
        assert!(!is_local_video_mutation(""));
        assert_eq!(LOCAL_VIDEO_MUTATIONS.len(), 25);
    }

    fn download<'a>(files: &'a [DownloadFileSnapshot<'a>]) -> DownloadSnapshot<'a> {
        DownloadSnapshot {
            id: Field::Num(42.0),
            title: Field::Str("Journey"),
            status: Field::Str("downloading"),
            mode: Field::Str("video"),
            files: Some(files),
            ..DownloadSnapshot::default()
        }
    }

    #[test]
    fn download_progress_does_not_invalidate_search() {
        let file = DownloadFileSnapshot {
            video_id: Field::Str("local123456"),
            title: Field::Str("Mountain journey"),
            author: Field::Str("North Channel"),
            available: Field::Bool(true),
            ..DownloadFileSnapshot::default()
        };
        let files = [file];
        let previous = download(&files);
        // A byte-count update copies the same searchable fields.
        assert!(!has_download_search_changed(
            Some(&previous),
            &download(&[file])
        ));
        assert!(has_download_search_changed(None, &previous));
        let renamed = DownloadFileSnapshot {
            title: Field::Str("Renamed file"),
            ..file
        };
        assert!(has_download_search_changed(
            Some(&previous),
            &download(&[renamed])
        ));
        let unavailable = DownloadFileSnapshot {
            available: Field::Bool(false),
            ..file
        };
        assert!(has_download_search_changed(
            Some(&previous),
            &download(&[unavailable])
        ));
        let mut next = download(&files);
        next.playlist_key = Field::Str("saved");
        assert!(has_download_search_changed(Some(&previous), &next));
        let mut next = download(&files);
        next.retry_external_url = Field::Str("https://vimeo.com/123");
        assert!(has_download_search_changed(Some(&previous), &next));
        let mut next = download(&files);
        next.status = Field::Str("completed");
        assert!(has_download_search_changed(Some(&previous), &next));
        assert!(has_download_search_changed(Some(&previous), &download(&[])));
        // Nullish files read as an empty list on both sides.
        let mut no_files = download(&[]);
        no_files.files = None;
        assert!(!has_download_search_changed(
            Some(&no_files),
            &download(&[])
        ));
    }

    #[test]
    fn download_field_comparison_is_strict() {
        let files: [DownloadFileSnapshot<'_>; 0] = [];
        let previous = download(&files);
        // 42 !== "42": no coercion.
        let mut next = download(&files);
        next.id = Field::Str("42");
        assert!(has_download_search_changed(Some(&previous), &next));
        // Missing is not an empty string.
        let mut next = download(&files);
        next.playlist_key = Field::Str("");
        assert!(has_download_search_changed(Some(&previous), &next));
        // NaN !== NaN.
        let mut nan = download(&files);
        nan.id = Field::Num(f64::NAN);
        assert!(has_download_search_changed(Some(&nan), &nan));
        assert!(Field::Missing.strict_eq(Field::Missing));
        assert!(!Field::Bool(true).strict_eq(Field::Num(1.0)));
    }
}
