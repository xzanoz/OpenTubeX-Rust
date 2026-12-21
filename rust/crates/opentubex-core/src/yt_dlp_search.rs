//! Port of `src/ytDlpSearch.js`.
//! Tests mirror `tests/unit/yt-dlp-search.test.mjs`, except the async
//! playlist enrichment: its two-worker concurrency and shared 10s deadline
//! have no synchronous equivalent, so `complete_yt_dlp_search_playlists`
//! takes a blocking loader and runs sequentially (same completion logic).
//! Non-string / non-number JS values are represented by `None`.

const SEARCH_PAGE_SIZE: usize = 20;
const MAX_SEARCH_PAGES: usize = 100;

fn js_length(value: &str) -> usize {
    value.encode_utf16().count()
}

/// `decodeURIComponent`: percent-decoding, `+` stays a plus.
fn decode_uri_component(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = value
                .get(index + 1..index + 3)
                .ok_or_else(|| "URI malformed".to_string())?;
            out.push(u8::from_str_radix(hex, 16).map_err(|_| "URI malformed".to_string())?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "URI malformed".to_string())
}

/// `URLSearchParams` serialization (application/x-www-form-urlencoded).
fn encode_search_param(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub fn build_yt_dlp_search_arguments(
    query: Option<&str>,
    params: Option<&str>,
    page: Option<f64>,
) -> Result<Vec<String>, String> {
    let (Some(query), Some(params), Some(page)) = (query, params, page) else {
        return Err("Invalid search request".into());
    };
    if query.trim().is_empty()
        || js_length(query) > 100
        || js_length(params) > 2048
        || page.fract() != 0.0
        || page < 1.0
        || page > MAX_SEARCH_PAGES as f64
    {
        return Err("Invalid search request".into());
    }
    let page = page as usize;
    let mut url = format!(
        "https://www.youtube.com/results?search_query={}",
        encode_search_param(query)
    );
    // YouTube.js already URI-encodes the protobuf filter value.
    if !params.is_empty() {
        url.push_str(&format!(
            "&sp={}",
            encode_search_param(&decode_uri_component(params)?)
        ));
    }
    Ok(vec![
        "--ignore-config".into(),
        "--flat-playlist".into(),
        "--dump-single-json".into(),
        "--playlist-start".into(),
        ((page - 1) * SEARCH_PAGE_SIZE + 1).to_string(),
        "--playlist-end".into(),
        (page * SEARCH_PAGE_SIZE).to_string(),
        "--no-warnings".into(),
        "--no-progress".into(),
        "--socket-timeout".into(),
        "15".into(),
        "--".into(),
        url,
    ])
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Thumbnail {
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SearchEntry {
    pub id: Option<String>,
    pub title: Option<String>,
    pub channel: Option<String>,
    pub uploader: Option<String>,
    pub channel_id: Option<String>,
    pub duration: Option<f64>,
    pub view_count: Option<f64>,
    pub timestamp: Option<f64>,
    pub thumbnails: Option<Vec<Thumbnail>>,
    pub channel_follower_count: Option<f64>,
    pub ie_key: Option<String>,
    pub playlist_count: Option<f64>,
    pub live_status: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SearchResult {
    Channel {
        id: String,
        name: String,
        thumbnail: String,
        subscribers: f64,
    },
    Playlist {
        playlist_id: String,
        title: String,
        channel_name: String,
        channel_id: String,
        thumbnail: String,
        video_count: Option<f64>,
    },
    Video {
        video_id: String,
        title: String,
        author: String,
        author_id: String,
        video_thumbnails: Vec<Thumbnail>,
        /// `None` when yt-dlp leaves out views it can't parse: unknown,
        /// not zero.
        view_count: Option<f64>,
        /// Seconds, or empty when unknown (JS `duration ?? ''`).
        length_seconds: Option<f64>,
        live_now: bool,
        is_upcoming: bool,
        is_short: bool,
        /// Milliseconds, present only for a finite `timestamp`.
        published: Option<f64>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct NormalizedSearchResults {
    pub results: Vec<SearchResult>,
    pub has_more_results: bool,
}

fn is_word_or_dash(value: &str) -> bool {
    value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// `isVideoId` from sharedUtils.js: `/^[\w-]{11}$/`.
fn is_video_id(value: Option<&str>) -> bool {
    value.is_some_and(|value| value.len() == 11 && is_word_or_dash(value))
}

pub fn normalize_yt_dlp_search_results(
    entries: Option<&[Option<SearchEntry>]>,
    page: usize,
) -> Result<NormalizedSearchResults, String> {
    let entries = entries.ok_or_else(|| "Invalid search response".to_string())?;
    let results = entries
        .iter()
        .flatten()
        .filter_map(|entry| {
            let title = entry
                .title
                .as_ref()
                .filter(|title| !title.trim().is_empty())?;
            let thumbnail = entry
                .thumbnails
                .as_ref()
                .and_then(|thumbnails| thumbnails.iter().find_map(|item| item.url.clone()))
                .unwrap_or_default();
            let id = entry.id.as_deref().unwrap_or_default();
            // `/^UC[\w-]{22}$/`
            if id.len() == 24 && id.starts_with("UC") && is_word_or_dash(&id[2..]) {
                // The Invidious card rewrites YouTube image URLs to its
                // instance. Cookie search uses YouTube directly, just like
                // the other local channel results.
                return Some(SearchResult::Channel {
                    id: id.to_string(),
                    name: title.clone(),
                    thumbnail: match thumbnail.strip_prefix("//") {
                        Some(rest) => format!("https://{rest}"),
                        None => thumbnail,
                    },
                    subscribers: entry.channel_follower_count.unwrap_or(0.0),
                });
            }
            if entry.ie_key.as_deref() == Some("YoutubeTab")
                && !id.is_empty()
                && is_word_or_dash(id)
            {
                return Some(SearchResult::Playlist {
                    playlist_id: id.to_string(),
                    title: title.clone(),
                    channel_name: entry
                        .channel
                        .clone()
                        .or_else(|| entry.uploader.clone())
                        .unwrap_or_default(),
                    channel_id: entry.channel_id.clone().unwrap_or_default(),
                    thumbnail,
                    video_count: entry.playlist_count,
                });
            }
            if !is_video_id(entry.id.as_deref()) {
                return None;
            }
            Some(SearchResult::Video {
                video_id: id.to_string(),
                title: title.clone(),
                author: entry
                    .channel
                    .clone()
                    .or_else(|| entry.uploader.clone())
                    .unwrap_or_default(),
                author_id: entry.channel_id.clone().unwrap_or_default(),
                video_thumbnails: entry.thumbnails.clone().unwrap_or_default(),
                view_count: entry.view_count,
                length_seconds: entry.duration,
                live_now: entry.live_status.as_deref() == Some("is_live"),
                is_upcoming: entry.live_status.as_deref() == Some("is_upcoming"),
                is_short: entry
                    .url
                    .as_deref()
                    .is_some_and(|url| url.contains("/shorts/")),
                published: entry
                    .timestamp
                    .filter(|timestamp| timestamp.is_finite())
                    .map(|timestamp| timestamp * 1000.0),
            })
        })
        .collect();
    Ok(NormalizedSearchResults {
        results,
        has_more_results: page < MAX_SEARCH_PAGES && entries.len() >= SEARCH_PAGE_SIZE,
    })
}

#[derive(Debug, Clone, Default)]
pub struct PlaylistInfo {
    pub playlist_count: Option<f64>,
    pub thumbnails: Option<Vec<Thumbnail>>,
}

/// Fills in missing playlist counts/thumbnails. A single unavailable
/// playlist must not discard the search results.
pub fn complete_yt_dlp_search_playlists(
    results: &[SearchResult],
    mut load_playlist: impl FnMut(&str) -> Result<PlaylistInfo, String>,
) -> Vec<SearchResult> {
    results
        .iter()
        .map(|result| match result {
            SearchResult::Playlist {
                playlist_id,
                thumbnail,
                video_count,
                ..
            } if video_count.is_none() || thumbnail.is_empty() => {
                match load_playlist(playlist_id) {
                    Ok(info) => {
                        let mut completed = result.clone();
                        if let SearchResult::Playlist {
                            thumbnail: completed_thumbnail,
                            video_count: completed_count,
                            ..
                        } = &mut completed
                        {
                            *completed_count = info.playlist_count.or(*completed_count);
                            if completed_thumbnail.is_empty() {
                                *completed_thumbnail = info
                                    .thumbnails
                                    .as_ref()
                                    .and_then(|thumbnails| {
                                        thumbnails.iter().find_map(|item| item.url.clone())
                                    })
                                    .unwrap_or_default();
                            }
                        }
                        completed
                    }
                    Err(_) => result.clone(),
                }
            }
            _ => result.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, title: &str) -> Option<SearchEntry> {
        Some(SearchEntry {
            id: Some(id.into()),
            title: Some(title.into()),
            ..Default::default()
        })
    }

    #[test]
    fn preserves_the_query_and_filter_encoding_in_paginated_search_urls() {
        let args = build_yt_dlp_search_arguments(
            Some("age restricted search & --cookies other"),
            Some("EgIQAQ%3D%3D"),
            Some(2.0),
        )
        .unwrap();
        let url = args.last().unwrap();
        assert!(url.starts_with("https://www.youtube.com/results?"));
        assert!(url.contains("search_query=age+restricted+search+%26+--cookies+other"));
        assert!(url.contains("&sp=EgIQAQ%3D%3D"));
        let start = args
            .iter()
            .position(|arg| arg == "--playlist-start")
            .unwrap();
        assert_eq!(args[start + 1], "21");
        let end = args.iter().position(|arg| arg == "--playlist-end").unwrap();
        assert_eq!(args[end + 1], "40");
        assert!(args.iter().any(|arg| arg == "--ignore-config"));
        assert!(args.iter().any(|arg| arg == "--flat-playlist"));
    }

    #[test]
    fn rejects_invalid_search_requests_before_launching_yt_dlp() {
        for query in [Some(""), Some(" "), None, Some(&"a".repeat(101))] {
            assert!(build_yt_dlp_search_arguments(query, Some(""), Some(1.0)).is_err());
        }
        for page in [0.0, -1.0, 1.5, 101.0] {
            assert!(build_yt_dlp_search_arguments(Some("query"), Some(""), Some(page)).is_err());
        }
        // A non-number page (`'1'` in JS).
        assert!(build_yt_dlp_search_arguments(Some("query"), Some(""), None).is_err());
        assert!(build_yt_dlp_search_arguments(Some("query"), Some("%bad"), Some(1.0)).is_err());
    }

    #[test]
    fn maps_flat_search_videos_and_skips_invalid_entries() {
        let entries = vec![
            None,
            entry("invalid", "Invalid"),
            Some(SearchEntry {
                id: Some("dQw4w9WgXcQ".into()),
                title: Some("Search result".into()),
                channel: Some("Creator".into()),
                channel_id: Some("UCcreator".into()),
                duration: Some(120.0),
                view_count: Some(42.0),
                timestamp: Some(100.0),
                thumbnails: Some(vec![Thumbnail {
                    url: Some("https://i.ytimg.com/example.jpg".into()),
                }]),
                ..Default::default()
            }),
        ];
        let normalized = normalize_yt_dlp_search_results(Some(&entries), 1).unwrap();
        assert_eq!(normalized.results.len(), 1);
        match &normalized.results[0] {
            SearchResult::Video {
                video_id,
                title,
                author,
                length_seconds,
                published,
                video_thumbnails,
                ..
            } => {
                assert_eq!(video_id, "dQw4w9WgXcQ");
                assert_eq!(title, "Search result");
                assert_eq!(author, "Creator");
                assert_eq!(*length_seconds, Some(120.0));
                assert_eq!(*published, Some(100000.0));
                assert_eq!(
                    video_thumbnails[0].url.as_deref(),
                    Some("https://i.ytimg.com/example.jpg")
                );
            }
            other => panic!("expected video, got {other:?}"),
        }
        assert!(!normalized.has_more_results);
    }

    #[test]
    fn keeps_views_unknown_when_yt_dlp_could_not_parse_them() {
        let entries = vec![entry("dQw4w9WgXcQ", "Video")];
        let normalized = normalize_yt_dlp_search_results(Some(&entries), 1).unwrap();
        match &normalized.results[0] {
            SearchResult::Video { view_count, .. } => assert_eq!(*view_count, None),
            other => panic!("expected video, got {other:?}"),
        }
    }

    #[test]
    fn marks_full_pages_for_continuation_and_empty_pages_as_exhausted() {
        let full = vec![entry("dQw4w9WgXcQ", "Video"); 20];
        assert!(
            normalize_yt_dlp_search_results(Some(&full), 1)
                .unwrap()
                .has_more_results
        );
        assert!(
            !normalize_yt_dlp_search_results(Some(&[]), 1)
                .unwrap()
                .has_more_results
        );
        assert!(normalize_yt_dlp_search_results(None, 1).is_err());
        // Stops continuation at the last supported search page.
        assert!(
            normalize_yt_dlp_search_results(Some(&full), 99)
                .unwrap()
                .has_more_results
        );
        assert!(
            !normalize_yt_dlp_search_results(Some(&full), 100)
                .unwrap()
                .has_more_results
        );
    }

    #[test]
    fn maps_channel_and_playlist_results() {
        let entries = vec![
            Some(SearchEntry {
                id: Some(format!("UC{}", "x".repeat(22))),
                title: Some("Creator".into()),
                channel_follower_count: Some(42.0),
                thumbnails: Some(vec![Thumbnail {
                    url: Some("https://example.test/avatar".into()),
                }]),
                ..Default::default()
            }),
            Some(SearchEntry {
                id: Some("PLplaylist".into()),
                ie_key: Some("YoutubeTab".into()),
                title: Some("Playlist".into()),
                channel: Some("Creator".into()),
                channel_id: Some("UCcreator".into()),
                playlist_count: Some(3.0),
                thumbnails: Some(vec![Thumbnail {
                    url: Some("https://example.test/playlist".into()),
                }]),
                ..Default::default()
            }),
        ];
        let normalized = normalize_yt_dlp_search_results(Some(&entries), 1).unwrap();
        match &normalized.results[0] {
            SearchResult::Channel {
                id,
                name,
                thumbnail,
                subscribers,
            } => {
                assert_eq!(thumbnail, "https://example.test/avatar");
                assert_eq!(name, "Creator");
                assert_eq!(id, &format!("UC{}", "x".repeat(22)));
                assert_eq!(*subscribers, 42.0);
            }
            other => panic!("expected channel, got {other:?}"),
        }
        match &normalized.results[1] {
            SearchResult::Playlist {
                playlist_id,
                thumbnail,
                channel_id,
                video_count,
                ..
            } => {
                assert_eq!(playlist_id, "PLplaylist");
                assert_eq!(thumbnail, "https://example.test/playlist");
                assert_eq!(channel_id, "UCcreator");
                assert_eq!(*video_count, Some(3.0));
            }
            other => panic!("expected playlist, got {other:?}"),
        }
    }

    #[test]
    fn normalizes_protocol_relative_channel_avatars() {
        let entries = vec![Some(SearchEntry {
            id: Some(format!("UC{}", "x".repeat(22))),
            title: Some("Creator".into()),
            thumbnails: Some(vec![Thumbnail {
                url: Some("//yt3.ggpht.com/avatar".into()),
            }]),
            ..Default::default()
        })];
        let normalized = normalize_yt_dlp_search_results(Some(&entries), 1).unwrap();
        match &normalized.results[0] {
            SearchResult::Channel { thumbnail, .. } => {
                assert_eq!(thumbnail, "https://yt3.ggpht.com/avatar")
            }
            other => panic!("expected channel, got {other:?}"),
        }
    }

    #[test]
    fn completes_flat_playlist_metadata_without_replacing_a_thumbnail() {
        let playlist = |id: &str, title: &str, count: Option<f64>, thumb: Option<&str>| {
            Some(SearchEntry {
                id: Some(id.into()),
                ie_key: Some("YoutubeTab".into()),
                title: Some(title.into()),
                playlist_count: count,
                thumbnails: thumb.map(|url| {
                    vec![Thumbnail {
                        url: Some(url.into()),
                    }]
                }),
                ..Default::default()
            })
        };
        let entries = vec![
            playlist("PLmissing", "Missing metadata", None, None),
            playlist(
                "PLcount",
                "Missing count",
                None,
                Some("https://i.ytimg.com/search.jpg"),
            ),
            playlist(
                "PLcomplete",
                "Complete",
                Some(0.0),
                Some("https://i.ytimg.com/empty.jpg"),
            ),
            entry("dQw4w9WgXcQ", "Video"),
        ];
        let results = normalize_yt_dlp_search_results(Some(&entries), 1)
            .unwrap()
            .results;
        let mut requested: Vec<String> = Vec::new();
        let completed = complete_yt_dlp_search_playlists(&results, |id| {
            requested.push(id.to_string());
            Ok(PlaylistInfo {
                playlist_count: Some(10.0),
                thumbnails: Some(vec![Thumbnail {
                    url: Some("https://i.ytimg.com/playlist.jpg".into()),
                }]),
            })
        });
        assert_eq!(requested, ["PLmissing", "PLcount"]);
        let fields = |result: &SearchResult| match result {
            SearchResult::Playlist {
                thumbnail,
                video_count,
                ..
            } => (thumbnail.clone(), *video_count),
            other => panic!("expected playlist, got {other:?}"),
        };
        assert_eq!(
            fields(&completed[0]),
            ("https://i.ytimg.com/playlist.jpg".into(), Some(10.0))
        );
        assert_eq!(
            fields(&completed[1]),
            ("https://i.ytimg.com/search.jpg".into(), Some(10.0))
        );
        assert_eq!(fields(&completed[2]).1, Some(0.0));
        assert_eq!(completed[3], results[3]);
    }

    #[test]
    fn retains_results_and_unknown_count_when_playlist_metadata_fails() {
        let entries = vec![Some(SearchEntry {
            id: Some("PLunavailable".into()),
            ie_key: Some("YoutubeTab".into()),
            title: Some("Unavailable".into()),
            ..Default::default()
        })];
        let results = normalize_yt_dlp_search_results(Some(&entries), 1)
            .unwrap()
            .results;
        let completed = complete_yt_dlp_search_playlists(&results, |_| Err("Unavailable".into()));
        assert_eq!(completed, results);
        match &completed[0] {
            SearchResult::Playlist { video_count, .. } => assert_eq!(*video_count, None),
            other => panic!("expected playlist, got {other:?}"),
        }
    }
}
