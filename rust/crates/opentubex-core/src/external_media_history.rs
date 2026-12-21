//! History and playlist identity for media from other sites, ported from
//! `src/renderer/helpers/externalMediaHistory.js`.
//!
//! Such media is keyed by its plain web address, which never looks like a
//! YouTube video ID. Storage is the caller's: legacy positions arrive as
//! key/value pairs and removal returns the keys to delete.

pub const LEGACY_POSITION_PREFIX: &str = "externalMediaPosition:";

/// The address in the form the history saves it, or `None` for non-web
/// addresses and addresses carrying credentials.
pub fn get_external_media_history_id(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    if authority.is_empty()
        || authority.contains('@')
        || authority.contains([' ', '[', ']'].as_slice()) && !authority.starts_with('[')
    {
        return None;
    }
    if authority.starts_with('[') && !authority.contains(']') {
        return None;
    }
    let host = authority.to_ascii_lowercase();
    let tail = if tail.is_empty() { "/" } else { tail };
    Some(format!("{scheme}://{host}{tail}"))
}

/// Whether an ID keys media from another site (schemes are case-insensitive,
/// and imports can have any case).
pub fn is_external_media_history_id(video_id: &str) -> bool {
    let lower = video_id.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// Whether saved data keys media from another site by a plain web address in
/// the form the history saves.
pub fn is_valid_external_media_id(video_id: &str) -> bool {
    is_external_media_history_id(video_id)
        && get_external_media_history_id(video_id).as_deref() == Some(video_id)
}

/// Playlists synced with a YouTube account only take YouTube videos.
pub fn playlist_takes_video(playlist_is_youtube_synced: bool, video_id: &str) -> bool {
    !playlist_is_youtube_synced || !is_external_media_history_id(video_id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedVideo {
    pub video_id: String,
    pub title: String,
}

/// Imported playlist entries of media from other sites, keyed by their
/// address in the form the history saves. Entries with other addresses, such
/// as ones with credentials, are left out. YouTube videos stay as they are.
pub fn normalize_imported_playlist_videos(videos: Vec<ImportedVideo>) -> Vec<ImportedVideo> {
    videos
        .into_iter()
        .filter_map(|video| {
            if !is_external_media_history_id(&video.video_id) {
                return Some(video);
            }
            let video_id = get_external_media_history_id(&video.video_id)?;
            Some(ImportedVideo { video_id, ..video })
        })
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct ExternalMediaItem {
    pub url: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub thumbnail: Option<String>,
    pub duration: f64,
    pub published: f64,
    pub view_count: Option<f64>,
    pub is_live: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExternalMediaPlaylistEntry {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub thumbnail: Option<String>,
    pub length_seconds: f64,
    pub published: f64,
    pub view_count: Option<f64>,
}

/// The entry that saves a feed item in a playlist. Live streams play from
/// their channel's address, which every broadcast shares, so they have none.
pub fn external_media_playlist_entry(
    item: &ExternalMediaItem,
) -> Option<ExternalMediaPlaylistEntry> {
    let video_id = get_external_media_history_id(&item.url)?;
    if item.is_live {
        return None;
    }
    Some(ExternalMediaPlaylistEntry {
        title: if item.title.is_empty() {
            video_id.clone()
        } else {
            item.title.clone()
        },
        video_id,
        author: item.author.clone(),
        author_id: item.author_id.clone(),
        thumbnail: item.thumbnail.clone().filter(|t| !t.is_empty()),
        length_seconds: if item.duration.is_finite() && item.duration > 0.0 {
            item.duration
        } else {
            0.0
        },
        published: if item.published.is_finite() && item.published > 0.0 {
            item.published
        } else {
            0.0
        },
        view_count: item.view_count.filter(|count| count.is_finite()),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct LegacyHistoryRecord {
    pub video_id: String,
    pub title: String,
    pub watch_progress: f64,
    pub length_seconds: f64,
    pub is_watched: bool,
    pub time_watched: f64,
}

fn json_number(json: &str, key: &str) -> Option<f64> {
    let rest = json.split(&format!("\"{key}\"")).nth(1)?;
    let rest = rest.trim_start().strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')))
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// Turns the positions saved before media from other sites had history
/// records into records. Records the history already has win, and positions
/// saved before `cutoff` are dropped. Returns the records and every legacy
/// key found, for [`remove_legacy_external_media_positions`].
pub fn read_legacy_external_media_positions(
    storage: &[(String, String)],
    existing_video_ids: &[&str],
    cutoff: Option<f64>,
) -> (Vec<LegacyHistoryRecord>, Vec<String>) {
    let mut records = Vec::new();
    let mut keys = Vec::new();
    for (key, value) in storage {
        let Some(address) = key.strip_prefix(LEGACY_POSITION_PREFIX) else {
            continue;
        };
        keys.push(key.clone());
        let Some(video_id) = get_external_media_history_id(address) else {
            continue;
        };
        let value = value.trim();
        if !value.starts_with('{') || !value.ends_with('}') {
            continue;
        }
        let (Some(seconds), Some(updated_at)) = (
            json_number(value, "seconds"),
            json_number(value, "updatedAt"),
        ) else {
            continue;
        };
        if existing_video_ids.contains(&video_id.as_str())
            || !seconds.is_finite()
            || seconds < 0.0
            || !updated_at.is_finite()
            || cutoff.is_some_and(|cutoff| updated_at < cutoff)
        {
            continue;
        }
        let duration = json_number(value, "duration").unwrap_or(0.0);
        records.push(LegacyHistoryRecord {
            title: video_id.clone(),
            video_id,
            watch_progress: seconds,
            length_seconds: if duration.is_finite() && duration > 0.0 {
                duration
            } else {
                0.0
            },
            is_watched: value.contains("\"watched\":true") || value.contains("\"watched\": true"),
            time_watched: updated_at,
        });
    }
    (records, keys)
}

/// Removes the legacy position keys from the caller's storage pairs.
pub fn remove_legacy_external_media_positions(
    storage: &mut Vec<(String, String)>,
    keys: &[String],
) {
    storage.retain(|(key, _)| !keys.contains(key));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn position(url: &str, value: &str) -> (String, String) {
        (format!("{LEGACY_POSITION_PREFIX}{url}"), value.to_string())
    }

    #[test]
    fn saved_external_positions_become_history_records_and_are_then_removed() {
        let mut storage = vec![
            position(
                "https://videos.example.test/partly",
                r#"{"seconds":12,"duration":60,"updatedAt":3000}"#,
            ),
            position(
                "https://videos.example.test/finished",
                r#"{"seconds":0,"watched":true,"updatedAt":2000}"#,
            ),
            position(
                "https://videos.example.test/played-since",
                r#"{"seconds":30,"updatedAt":2000}"#,
            ),
            position(
                "https://videos.example.test/expired",
                r#"{"seconds":5,"updatedAt":500}"#,
            ),
            position("https://videos.example.test/damaged", "{"),
            position(
                "ftp://videos.example.test/unsupported",
                r#"{"seconds":5,"updatedAt":2000}"#,
            ),
            ("unrelated".to_string(), "kept".to_string()),
        ];
        let (records, keys) = read_legacy_external_media_positions(
            &storage,
            &["https://videos.example.test/played-since"],
            Some(1000.0),
        );
        assert_eq!(
            records
                .iter()
                .map(|r| (
                    r.video_id.as_str(),
                    r.watch_progress,
                    r.length_seconds,
                    r.is_watched,
                    r.time_watched
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "https://videos.example.test/partly",
                    12.0,
                    60.0,
                    false,
                    3000.0
                ),
                (
                    "https://videos.example.test/finished",
                    0.0,
                    0.0,
                    true,
                    2000.0
                ),
            ]
        );
        remove_legacy_external_media_positions(&mut storage, &keys);
        assert_eq!(
            storage
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            ["unrelated"]
        );
    }

    #[test]
    fn imported_playlists_keep_media_from_other_sites_only_by_a_plain_web_address() {
        let imported = [
            ("abcdefghijk", "Video"),
            ("https://podcast.example.test/episode.mp3", "Saved form"),
            ("https://PODCAST.example.test", "Other form"),
            (
                "HTTPS://podcast.example.test/upper.mp3",
                "Upper-case scheme",
            ),
            (
                "https://user:secret@podcast.example.test/private.mp3",
                "Credentials",
            ),
            (
                "HTTPS://user:secret@podcast.example.test/private.mp3",
                "Upper-case credentials",
            ),
            ("https://[broken", "Invalid"),
        ]
        .into_iter()
        .map(|(video_id, title)| ImportedVideo {
            video_id: video_id.to_string(),
            title: title.to_string(),
        })
        .collect();
        let ids: Vec<String> = normalize_imported_playlist_videos(imported)
            .into_iter()
            .map(|video| video.video_id)
            .collect();
        assert_eq!(
            ids,
            [
                "abcdefghijk",
                "https://podcast.example.test/episode.mp3",
                "https://podcast.example.test/",
                "https://podcast.example.test/upper.mp3",
            ]
        );

        // Playlists synced with YouTube only take YouTube videos.
        assert!(playlist_takes_video(true, "abcdefghijk"));
        assert!(!playlist_takes_video(
            true,
            "https://podcast.example.test/episode.mp3"
        ));
        assert!(playlist_takes_video(
            false,
            "https://podcast.example.test/episode.mp3"
        ));

        // Live streams play from their channel's address, which every broadcast shares.
        let live = ExternalMediaItem {
            url: "https://twitch.example.test/channel".to_string(),
            title: "Live".to_string(),
            is_live: true,
            ..Default::default()
        };
        assert_eq!(external_media_playlist_entry(&live), None);
        let private = ExternalMediaItem {
            url: "https://user:secret@podcast.example.test/a.mp3".to_string(),
            title: "Private".to_string(),
            ..Default::default()
        };
        assert_eq!(external_media_playlist_entry(&private), None);
    }
}
