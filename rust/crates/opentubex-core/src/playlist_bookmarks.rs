//! Port of `src/renderer/helpers/playlist-bookmarks.js`.
//!
//! Caller boundary: fields beyond the ones modeled here (extra keys a saved
//! bookmark, its `playlist` or its `uploader` may carry) are not represented,
//! so the caller preserves them when it stores an updated bookmark, and the
//! unchanged check compares the modeled fields where the original compares
//! the whole JSON. `savedAt`'s `Date.now()` default is the caller's clock.
//! `parseLocalPlaylistLastUpdated`'s date parsers (`parseRelativeDay`,
//! `parseYouTubeDate`, `isLocalizedRelativeTime`, `calculatePublishedDate`)
//! and the local-timezone conversions arrive as closures. Tests mirror
//! `tests/unit/playlist-bookmarks.test.mjs`, with those closures stubbed to
//! the values the JS parsers return for the test strings.

const YOUTUBE_THUMBNAIL_ORIGIN: &str = "https://i.ytimg.com";
const YOUTUBE_AVATAR_ORIGIN: &str = "https://yt3.googleusercontent.com";

fn canonical_youtube_image_url(
    url: Option<&str>,
    proxied_path: &str,
    youtube_origin: &str,
) -> Option<String> {
    let url = url.filter(|url| !url.is_empty())?;
    // The original parses with `new URL(url)` and returns the input when
    // that throws (for example a relative path). Only the pathname and
    // search of an absolute `scheme://authority/path?search` URL matter
    // here; a fragment is dropped by the rewrite, as in the original.
    let Some(authority_start) = url.find("://").map(|index| index + 3) else {
        return Some(url.to_string());
    };
    let rest = &url[authority_start..];
    let Some(path_start) = rest.find('/') else {
        return Some(url.to_string());
    };
    let path_and_search = &rest[path_start..];
    let (pathname, search) = match path_and_search.find(['?', '#']) {
        Some(index) if path_and_search.as_bytes()[index] == b'?' => {
            let (pathname, search_and_fragment) = path_and_search.split_at(index);
            let search = search_and_fragment
                .split('#')
                .next()
                .unwrap_or(search_and_fragment);
            (pathname, search)
        }
        Some(index) => (&path_and_search[..index], ""),
        None => (path_and_search, ""),
    };
    match pathname.strip_prefix(proxied_path) {
        Some(tail) => Some(format!("{youtube_origin}{tail}{search}")),
        None => Some(url.to_string()),
    }
}

pub fn canonical_playlist_thumbnail_url(url: Option<&str>) -> Option<String> {
    canonical_youtube_image_url(url, "/vi/", &format!("{YOUTUBE_THUMBNAIL_ORIGIN}/vi/"))
}

pub fn canonical_channel_avatar_url(url: Option<&str>) -> Option<String> {
    canonical_youtube_image_url(url, "/ggpht/", &format!("{YOUTUBE_AVATAR_ORIGIN}/"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct BookmarkPlaylist {
    pub id: String,
    pub title: String,
    pub description: String,
    pub thumbnail_url: Option<String>,
    pub video_count: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BookmarkUploader {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
    pub verified: bool,
}

/// A saved playlist bookmark. `updated_at: None` mirrors the absent
/// `updatedAt` key and `is_show: false` the absent `isShow` key.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistBookmark {
    pub playlist: BookmarkPlaylist,
    pub uploader: BookmarkUploader,
    pub saved_at: f64,
    pub updated_at: Option<f64>,
    pub is_show: bool,
}

/// The metadata a bookmark is created from; `None` mirrors a JS
/// `null`/`undefined`/non-finite value for the optional fields.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistBookmarkInput {
    pub id: String,
    pub title: String,
    pub description: String,
    pub thumbnail_url: Option<String>,
    pub video_count: Option<f64>,
    pub uploader_id: String,
    pub uploader_name: String,
    pub uploader_avatar: Option<String>,
    pub uploader_verified: bool,
    pub updated_at: Option<f64>,
    pub is_show: bool,
    pub saved_at: f64,
}

fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite())
}

pub fn create_playlist_bookmark(input: PlaylistBookmarkInput) -> PlaylistBookmark {
    PlaylistBookmark {
        playlist: BookmarkPlaylist {
            id: input.id,
            title: input.title,
            description: input.description,
            thumbnail_url: canonical_playlist_thumbnail_url(input.thumbnail_url.as_deref()),
            video_count: finite(input.video_count),
        },
        uploader: BookmarkUploader {
            id: input.uploader_id,
            name: input.uploader_name,
            avatar: canonical_channel_avatar_url(input.uploader_avatar.as_deref()),
            verified: input.uploader_verified,
        },
        saved_at: input.saved_at,
        updated_at: finite(input.updated_at),
        is_show: input.is_show,
    }
}

/// Freshly loaded playlist metadata, as `updatePlaylistBookmarkMetadata`
/// receives it. `description: None` mirrors `null`/`undefined`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistBookmarkMetadata {
    pub title: String,
    pub description: Option<String>,
    pub thumbnail_url: Option<String>,
    pub video_count: Option<f64>,
    pub uploader_id: String,
    pub uploader_name: String,
    pub uploader_avatar: Option<String>,
    pub updated_at: Option<f64>,
    pub is_show: bool,
}

/// Applies freshly loaded playlist metadata to a saved playlist.
/// `updated_at` is when the channel last changed the playlist, and
/// `is_show` marks shows, which reopen with their seasons. Both stay local,
/// as sync only sends the `playlist` and `uploader` metadata. Only links to
/// shows say a playlist is one, so other links leave the mark.
///
/// Returns `None` when nothing changed, where the original returns the same
/// bookmark object.
pub fn update_playlist_bookmark_metadata(
    bookmark: &PlaylistBookmark,
    metadata: &PlaylistBookmarkMetadata,
) -> Option<PlaylistBookmark> {
    let mut updated = bookmark.clone();
    updated.playlist.title = metadata.title.clone();
    updated.playlist.description = metadata.description.clone().unwrap_or_default();
    updated.playlist.thumbnail_url =
        canonical_playlist_thumbnail_url(metadata.thumbnail_url.as_deref());
    updated.playlist.video_count = finite(metadata.video_count);
    updated.uploader.id = metadata.uploader_id.clone();
    updated.uploader.name = metadata.uploader_name.clone();
    updated.uploader.avatar = canonical_channel_avatar_url(metadata.uploader_avatar.as_deref());
    if let Some(updated_at) = finite(metadata.updated_at) {
        updated.updated_at = Some(updated_at);
    }
    if metadata.is_show {
        updated.is_show = true;
    }
    (updated != *bookmark).then_some(updated)
}

/// The date parsers and local-timezone conversions
/// [`parse_local_playlist_last_updated`] needs from its caller. Dates are
/// `(year, month, day)` with a 1-based month; timestamps are milliseconds.
pub struct PlaylistUpdatedDateDeps<'a> {
    pub parse_relative_day: &'a dyn Fn(&str) -> Option<i64>,
    pub parse_youtube_date: &'a dyn Fn(&str) -> Option<f64>,
    pub is_localized_relative_time: &'a dyn Fn(&str, bool) -> bool,
    pub calculate_published_date: &'a dyn Fn(&str) -> Option<f64>,
    /// Today's local date, the original's `new Date()`.
    pub today: (i32, u32, u32),
    /// The local date a timestamp falls on.
    pub local_date_of: &'a dyn Fn(f64) -> (i32, u32, u32),
    /// The timestamp of the start of a local day.
    pub local_day_start: &'a dyn Fn(i32, u32, u32) -> f64,
}

/// Parses the update text of a YouTube playlist, such as "Last updated on
/// Jun 17, 2014", "Zuletzt am 17.06.2014 aktualisiert", "Updated today" or
/// "Updated 3 days ago". The text names a day, so this returns the start of
/// that local day, which stays the same however often the playlist is
/// refreshed that day.
pub fn parse_local_playlist_last_updated(
    text: Option<&str>,
    deps: &PlaylistUpdatedDateDeps,
) -> Option<f64> {
    let text = text?;
    let day_offset = (deps.parse_relative_day)(text);
    let timestamp = if day_offset.is_none() {
        (deps.parse_youtube_date)(text)
    } else {
        None
    };
    let date = if let Some(day_offset) = day_offset {
        add_days(deps.today, day_offset)
    } else if let Some(timestamp) = timestamp {
        (deps.local_date_of)(timestamp)
    } else if contains_word_ago(text) || (deps.is_localized_relative_time)(text, true) {
        (deps.local_date_of)((deps.calculate_published_date)(text)?)
    } else {
        return None;
    };
    Some((deps.local_day_start)(date.0, date.1, date.2))
}

/// The original's `/\bago\b/i` test.
fn contains_word_ago(text: &str) -> bool {
    let bytes = text.as_bytes();
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    bytes.windows(3).enumerate().any(|(index, window)| {
        window.eq_ignore_ascii_case(b"ago")
            && (index == 0 || !is_word(bytes[index - 1]))
            && (index + 3 == bytes.len() || !is_word(bytes[index + 3]))
    })
}

/// Civil-date arithmetic (Howard Hinnant's algorithms), for the original's
/// `date.setDate(date.getDate() + dayOffset)`.
fn add_days((year, month, day): (i32, u32, u32), offset: i64) -> (i32, u32, u32) {
    let days = days_from_civil(year, month, day) + offset;
    civil_from_days(days)
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let day_of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    (
        (year + i64::from(month <= 2)) as i32,
        month as u32,
        day as u32,
    )
}

/// The fields `isValidPlaylistBookmark` checks, as the caller read them:
/// `None` mirrors a missing or non-string value.
pub struct PlaylistBookmarkShape<'a> {
    pub playlist_id: Option<&'a str>,
    pub playlist_title: Option<&'a str>,
    pub uploader_id: Option<&'a str>,
    pub uploader_name: Option<&'a str>,
}

pub fn is_valid_playlist_bookmark(bookmark: &PlaylistBookmarkShape) -> bool {
    matches!(bookmark.playlist_id, Some(id) if !id.is_empty())
        && bookmark.playlist_title.is_some()
        && matches!(bookmark.uploader_id, Some(id) if !id.is_empty())
        && bookmark.uploader_name.is_some()
}

/// A bookmark as playlist list data. `is_show: false` mirrors the absent
/// `isShow` key.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistBookmarkListData {
    pub title: String,
    pub playlist_name: String,
    pub description: String,
    pub playlist_id: String,
    pub playlist_thumbnail: String,
    pub author: String,
    pub author_id: String,
    pub author_verified: bool,
    pub author_thumbnails: Vec<String>,
    pub video_count: f64,
    pub created_at: f64,
    pub last_updated_at: f64,
    pub is_show: bool,
}

pub fn playlist_bookmark_to_list_data(bookmark: &PlaylistBookmark) -> PlaylistBookmarkListData {
    let saved_at = if bookmark.saved_at.is_finite() {
        bookmark.saved_at
    } else {
        0.0
    };
    PlaylistBookmarkListData {
        title: bookmark.playlist.title.clone(),
        playlist_name: bookmark.playlist.title.clone(),
        description: bookmark.playlist.description.clone(),
        playlist_id: bookmark.playlist.id.clone(),
        playlist_thumbnail: bookmark.playlist.thumbnail_url.clone().unwrap_or_default(),
        author: bookmark.uploader.name.clone(),
        author_id: bookmark.uploader.id.clone(),
        author_verified: bookmark.uploader.verified,
        author_thumbnails: bookmark
            .uploader
            .avatar
            .clone()
            .filter(|avatar| !avatar.is_empty())
            .into_iter()
            .collect(),
        video_count: finite(bookmark.playlist.video_count).unwrap_or(0.0),
        created_at: saved_at,
        // Sort saved playlists by the channel's last change once it is known
        last_updated_at: finite(bookmark.updated_at).unwrap_or(saved_at),
        is_show: bookmark.is_show,
    }
}

/// What sync sends for a bookmark: the scalar `playlist` and `uploader`
/// metadata, without the local `savedAt`/`updatedAt`/`isShow`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistBookmarkSyncData {
    pub playlist: BookmarkPlaylist,
    pub uploader: BookmarkUploader,
}

pub fn playlist_bookmark_for_sync(bookmark: &PlaylistBookmark) -> PlaylistBookmarkSyncData {
    PlaylistBookmarkSyncData {
        playlist: bookmark.playlist.clone(),
        uploader: bookmark.uploader.clone(),
    }
}

/// Merges the bookmark lists of a sync conflict retry: a bookmark deleted
/// on either side stays deleted, a remote-only addition is kept, and where
/// both sides changed the same bookmark the local one wins unless only the
/// remote changed. Entries are compared as whole values, as the original
/// compares their JSON. Order follows the original's ID set: remote IDs
/// first, then local-only, then original-only.
pub fn merge_playlist_bookmark_conflict<T: Clone + PartialEq>(
    original: &[T],
    local: &[T],
    remote: &[T],
    playlist_id: impl Fn(&T) -> &str,
) -> Vec<T> {
    fn by_id<'a, T>(entries: &'a [T], playlist_id: &impl Fn(&T) -> &str) -> Vec<(&'a str, &'a T)> {
        // A JS `Map` keeps the first position of a repeated key and the
        // last value.
        let mut map: Vec<(&str, &T)> = Vec::new();
        for entry in entries {
            let id = playlist_id(entry);
            match map.iter_mut().find(|(key, _)| *key == id) {
                Some(slot) => slot.1 = entry,
                None => map.push((id, entry)),
            }
        }
        map
    }
    let original_by_id = by_id(original, &playlist_id);
    let local_by_id = by_id(local, &playlist_id);
    let remote_by_id = by_id(remote, &playlist_id);
    fn lookup<'a, T>(map: &[(&str, &'a T)], id: &str) -> Option<&'a T> {
        map.iter()
            .find(|(key, _)| *key == id)
            .map(|(_, entry)| *entry)
    }

    let mut ids: Vec<&str> = Vec::new();
    for map in [&remote_by_id, &local_by_id, &original_by_id] {
        for (id, _) in map {
            if !ids.contains(id) {
                ids.push(id);
            }
        }
    }

    ids.into_iter()
        .filter_map(|id| {
            let original_entry = lookup(&original_by_id, id);
            let local_entry = lookup(&local_by_id, id);
            let remote_entry = lookup(&remote_by_id, id);
            if original_entry.is_some() && (local_entry.is_none() || remote_entry.is_none()) {
                return None;
            }
            let Some(local_entry) = local_entry else {
                return remote_entry.cloned();
            };
            if remote_entry.is_none() || original_entry.is_none() {
                return Some(local_entry.clone());
            }
            let local_changed = Some(local_entry) != original_entry;
            let remote_changed = remote_entry != original_entry;
            Some(
                if remote_changed && !local_changed {
                    remote_entry.expect("checked above")
                } else {
                    local_entry
                }
                .clone(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bookmark(id: &str, saved_at: f64) -> PlaylistBookmark {
        create_playlist_bookmark(PlaylistBookmarkInput {
            id: id.to_string(),
            title: format!("Playlist {id}"),
            description: "A saved YouTube playlist".to_string(),
            thumbnail_url: Some(format!("https://invidious.test/vi/{id}/hqdefault.jpg")),
            video_count: Some(4.0),
            uploader_id: format!("channel-{id}"),
            uploader_name: format!("Channel {id}"),
            uploader_avatar: Some(format!("https://invidious.test/ggpht/avatar-{id}")),
            uploader_verified: false,
            updated_at: None,
            is_show: false,
            saved_at,
        })
    }

    fn metadata(saved: &PlaylistBookmark) -> PlaylistBookmarkMetadata {
        PlaylistBookmarkMetadata {
            title: saved.playlist.title.clone(),
            description: Some(saved.playlist.description.clone()),
            thumbnail_url: saved.playlist.thumbnail_url.clone(),
            video_count: saved.playlist.video_count,
            uploader_id: saved.uploader.id.clone(),
            uploader_name: saved.uploader.name.clone(),
            uploader_avatar: saved.uploader.avatar.clone(),
            updated_at: None,
            is_show: false,
        }
    }

    #[test]
    fn creates_portable_bookmark_metadata_and_list_data() {
        let saved = bookmark("local", 123.0);
        assert_eq!(
            saved.playlist.thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/local/hqdefault.jpg")
        );
        assert_eq!(
            saved.uploader.avatar.as_deref(),
            Some("https://yt3.googleusercontent.com/avatar-local")
        );
        let list = playlist_bookmark_to_list_data(&saved);
        assert_eq!(list.title, "Playlist local");
        assert_eq!(
            list.playlist_thumbnail,
            "https://i.ytimg.com/vi/local/hqdefault.jpg"
        );
        assert_eq!(list.author, "Channel local");
        assert!(!list.author_verified);
        assert_eq!(
            list.author_thumbnails,
            vec!["https://yt3.googleusercontent.com/avatar-local".to_string()]
        );
        assert_eq!(list.video_count, 4.0);
        assert_eq!(list.created_at, 123.0);
        assert_eq!(list.last_updated_at, 123.0);
        assert!(!list.is_show);
    }

    #[test]
    fn saved_shows_reopen_as_shows_which_plain_links_keep() {
        let saved = bookmark("show", 123.0);
        let show = update_playlist_bookmark_metadata(
            &saved,
            &PlaylistBookmarkMetadata {
                is_show: true,
                ..metadata(&saved)
            },
        )
        .expect("the show mark changes the bookmark");
        assert!(playlist_bookmark_to_list_data(&show).is_show);
        assert_eq!(
            update_playlist_bookmark_metadata(&show, &metadata(&saved)),
            None
        );
        assert_eq!(
            playlist_bookmark_for_sync(&show),
            playlist_bookmark_for_sync(&saved)
        );
    }

    #[test]
    fn preserves_deletions_during_a_sync_conflict_retry() {
        let deleted = playlist_bookmark_for_sync(&bookmark("deleted", 123.0));
        let unchanged = playlist_bookmark_for_sync(&bookmark("unchanged", 123.0));
        let mut remote_changed = unchanged.clone();
        remote_changed.playlist.title = "Changed remotely".to_string();
        let remote_added = playlist_bookmark_for_sync(&bookmark("remote-added", 123.0));

        let merged = merge_playlist_bookmark_conflict(
            &[deleted.clone(), unchanged.clone()],
            std::slice::from_ref(&unchanged),
            &[deleted, remote_changed.clone(), remote_added.clone()],
            |entry| &entry.playlist.id,
        );
        assert_eq!(merged, vec![remote_changed, remote_added]);
    }

    #[test]
    fn sorts_by_the_channel_update_date_without_syncing_it() {
        let saved = bookmark("updated", 123.0);
        let updated = update_playlist_bookmark_metadata(
            &saved,
            &PlaylistBookmarkMetadata {
                video_count: Some(5.0),
                updated_at: Some(456.0),
                ..metadata(&saved)
            },
        )
        .expect("the count and date change the bookmark");
        assert_eq!(updated.playlist.video_count, Some(5.0));
        assert_eq!(
            playlist_bookmark_to_list_data(&updated).last_updated_at,
            456.0
        );
        assert_eq!(playlist_bookmark_to_list_data(&updated).created_at, 123.0);
        // Refreshing without changes or an update date keeps the saved entry
        let refresh = PlaylistBookmarkMetadata {
            video_count: Some(5.0),
            ..metadata(&saved)
        };
        assert_eq!(update_playlist_bookmark_metadata(&updated, &refresh), None);
    }

    #[test]
    fn parses_the_update_date_as_a_local_day() {
        // Stubs return what the JS parsers return for these strings on
        // 2026-11-10; local conversions use a fixed UTC day here.
        let deps = PlaylistUpdatedDateDeps {
            parse_relative_day: &|text| match text {
                "Updated today" => Some(0),
                "Updated yesterday" => Some(-1),
                _ => None,
            },
            parse_youtube_date: &|text| {
                (text == "Last updated on Jun 17, 2014").then_some(1_402_963_200_000.0)
            },
            is_localized_relative_time: &|_, _| false,
            calculate_published_date: &|text| {
                (text == "Updated 3 days ago").then_some(1_793_923_200_000.0)
            },
            today: (2026, 11, 10),
            local_date_of: &|timestamp| {
                if timestamp == 1_402_963_200_000.0 {
                    (2014, 6, 17)
                } else {
                    (2026, 11, 7)
                }
            },
            local_day_start: &|year, month, day| {
                days_from_civil(year, month, day) as f64 * 86_400_000.0
            },
        };
        let day = |year, month, day| days_from_civil(year, month, day) as f64 * 86_400_000.0;
        assert_eq!(
            parse_local_playlist_last_updated(Some("Last updated on Jun 17, 2014"), &deps),
            Some(day(2014, 6, 17))
        );
        assert_eq!(
            parse_local_playlist_last_updated(Some("Updated today"), &deps),
            Some(day(2026, 11, 10))
        );
        assert_eq!(
            parse_local_playlist_last_updated(Some("Updated yesterday"), &deps),
            Some(day(2026, 11, 9))
        );
        assert_eq!(
            parse_local_playlist_last_updated(Some("Updated 3 days ago"), &deps),
            Some(day(2026, 11, 7))
        );
        assert_eq!(
            parse_local_playlist_last_updated(Some("No views"), &deps),
            None
        );
        assert_eq!(parse_local_playlist_last_updated(None, &deps), None);
    }

    #[test]
    fn canonical_urls_and_validity_follow_the_source() {
        assert_eq!(canonical_playlist_thumbnail_url(None), None);
        assert_eq!(canonical_playlist_thumbnail_url(Some("")), None);
        assert_eq!(
            canonical_playlist_thumbnail_url(Some("not a url")).as_deref(),
            Some("not a url")
        );
        assert_eq!(
            canonical_channel_avatar_url(Some("https://example.test/other/avatar")).as_deref(),
            Some("https://example.test/other/avatar")
        );
        assert!(is_valid_playlist_bookmark(&PlaylistBookmarkShape {
            playlist_id: Some("id"),
            playlist_title: Some(""),
            uploader_id: Some("channel"),
            uploader_name: Some(""),
        }));
        assert!(!is_valid_playlist_bookmark(&PlaylistBookmarkShape {
            playlist_id: Some(""),
            playlist_title: Some("Title"),
            uploader_id: Some("channel"),
            uploader_name: Some("Name"),
        }));
    }
}
