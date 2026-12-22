//! The Apple TV library's pure decisions, ported from `src/tvos/library.js`.
//!
//! Caller boundary: the shared Vuex store, i18n, sync, and the native
//! emitter stay with the caller, which feeds profile, subscription,
//! history, and playlist shapes in and dispatches what these helpers
//! decide. Whether a history entry is external media
//! (`isExternalMediaHistoryId`), whether it is watched, and the watched
//! threshold check stay with the caller too, passed in as flags. Sorting
//! subscriptions by name uses the locale collation the caller provides,
//! since Rust has no `localeCompare`. No JavaScript unit test covers this
//! file directly (the tvOS core test drives the whole bundle), so the
//! tests below follow the branches of the source.

/// The main profile's ID, from `src/constants.js`.
pub const MAIN_PROFILE_ID: &str = "allChannels";
/// How many feed items the library returns.
pub const LIBRARY_FEED_LIMIT: usize = 200;
/// How many history entries the library returns.
pub const LIBRARY_HISTORY_LIMIT: usize = 300;
/// How many continue-watching entries the library returns.
pub const LIBRARY_CONTINUE_WATCHING_LIMIT: usize = 50;

/// `fallbackLocales`: the base language of a locale such as `es-MX`.
pub fn fallback_locales(locale: &str) -> Vec<String> {
    let base = locale.split('-').next().unwrap_or(locale);
    if base == locale {
        Vec::new()
    } else {
        vec![base.to_string()]
    }
}

/// The locale chain `messages` looks a key up in: the current locale, its
/// fallback, then `en-US`.
pub fn message_locale_chain(current_locale: &str) -> Vec<String> {
    let mut chain = vec![current_locale.to_string()];
    chain.extend(fallback_locales(current_locale));
    chain.push("en-US".to_string());
    chain
}

/// The raw-message lookup in `messages`: the first locale in the chain
/// whose message for the dotted key is a string. The caller passes each
/// locale's nested message value already walked to the key, with `None`
/// where the walk found nothing or a non-string; `translated` is the
/// `translate(key)` fallback.
pub fn raw_message<'a>(candidates: &[Option<&'a str>], translated: &'a str) -> &'a str {
    candidates
        .iter()
        .flatten()
        .next()
        .copied()
        .unwrap_or(translated)
}

/// One profile as the store keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryProfile {
    pub id: String,
    pub name: String,
    pub bg_color: String,
    pub text_color: String,
}

/// One profile as `profiles` returns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryProfileSummary {
    pub id: String,
    pub name: String,
    pub bg_color: String,
    pub text_color: String,
    pub is_active: bool,
}

/// `profiles`: the main profile shows the translated "All Channels" name,
/// which the caller passes in.
pub fn profile_summaries(
    profiles: &[LibraryProfile],
    active_id: Option<&str>,
    all_channels_name: &str,
) -> Vec<LibraryProfileSummary> {
    profiles
        .iter()
        .map(|profile| LibraryProfileSummary {
            id: profile.id.clone(),
            name: if profile.id == MAIN_PROFILE_ID {
                all_channels_name.to_string()
            } else {
                profile.name.clone()
            },
            bg_color: profile.bg_color.clone(),
            text_color: profile.text_color.clone(),
            is_active: Some(profile.id.as_str()) == active_id,
        })
        .collect()
}

/// One subscribed channel as the store keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryChannel {
    pub id: String,
    pub name: String,
    pub thumbnail: Option<String>,
    pub handle: Option<String>,
}

/// `subscriptions`: sorted by name with the caller's locale comparison,
/// with a protocol-relative thumbnail made `https`.
pub fn subscription_summaries(
    channels: &[LibraryChannel],
    compare_names: impl Fn(&str, &str) -> std::cmp::Ordering,
) -> Vec<LibraryChannel> {
    let mut sorted: Vec<LibraryChannel> = channels
        .iter()
        .map(|channel| LibraryChannel {
            thumbnail: channel.thumbnail.as_ref().map(|thumbnail| {
                thumbnail
                    .strip_prefix("//")
                    .map_or_else(|| thumbnail.clone(), |rest| format!("https://{rest}"))
            }),
            ..channel.clone()
        })
        .collect();
    // JavaScript's sort is stable, as is Rust's `sort_by`.
    sorted.sort_by(|a, b| compare_names(&a.name, &b.name));
    sorted
}

/// Whether `feed` reloads the channels first: on request, or when the
/// cache is empty.
pub fn feed_needs_refresh(refresh: bool, cached_video_count: usize) -> bool {
    refresh || cached_video_count == 0
}

/// The indexes `feed`, `history`, and `continueWatching` keep: the first
/// `limit` entries the caller's filter accepts (not a Short, a YouTube
/// video), in their original order.
pub fn kept_indexes(accepted: &[bool], limit: usize) -> Vec<usize> {
    accepted
        .iter()
        .enumerate()
        .filter(|(_, accepted)| **accepted)
        .map(|(index, _)| index)
        .take(limit)
        .collect()
}

/// What `saveProgress` decides the caller should dispatch.
#[derive(Clone, Debug, PartialEq)]
pub enum SaveProgressAction {
    /// History is not remembered; save nothing.
    Skip,
    /// Only the position changes, on the existing entry. `periodic` saves,
    /// made while the video plays, sync less often.
    UpdatePosition { position: i64, periodic: bool },
    /// A full history entry, with the fields the original fills from the
    /// video first and the existing entry second.
    UpdateHistory(Box<SaveProgressEntry>),
}

/// The full entry `saveProgress` builds. `published` keeps the original's
/// number-or-empty-string shape as text the caller formats back.
#[derive(Clone, Debug, PartialEq)]
pub struct SaveProgressEntry {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub published: String,
    pub description: String,
    pub view_count: f64,
    pub length_seconds: f64,
    pub watch_progress: i64,
    pub is_watched: bool,
}

/// The video `saveProgress` is called with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaveProgressVideo {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub length_seconds: Option<f64>,
    pub view_count: Option<f64>,
    pub published: Option<String>,
}

/// The existing history entry `saveProgress` reads, when there is one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaveProgressExisting {
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub published: Option<String>,
    pub description: Option<String>,
    pub view_count: Option<f64>,
    pub length_seconds: Option<f64>,
    pub is_watched: bool,
}

/// `saveProgress`'s decision. `reached_watched_threshold` is the caller's
/// `hasReachedWatchedThreshold(position, length, threshold)` for the
/// floored position, which the caller computes with
/// [`save_progress_position`]; it only marks the video watched when the
/// existing entry is not already watched, as in the original.
pub fn save_progress_action(
    remember_history: bool,
    video: &SaveProgressVideo,
    existing: Option<&SaveProgressExisting>,
    seconds: f64,
    watched: bool,
    periodic: bool,
    reached_watched_threshold: bool,
) -> SaveProgressAction {
    if !remember_history {
        return SaveProgressAction::Skip;
    }
    let position = save_progress_position(seconds);
    let watched =
        watched || (!existing.is_some_and(|entry| entry.is_watched) && reached_watched_threshold);
    if existing.is_some() && !watched {
        return SaveProgressAction::UpdatePosition { position, periodic };
    }
    SaveProgressAction::UpdateHistory(Box::new(SaveProgressEntry {
        video_id: video.id.clone(),
        title: video.title.clone(),
        author: video
            .author
            .clone()
            .or_else(|| existing.and_then(|entry| entry.author.clone()))
            .unwrap_or_default(),
        author_id: video
            .author_id
            .clone()
            .or_else(|| existing.and_then(|entry| entry.author_id.clone()))
            .unwrap_or_default(),
        published: video
            .published
            .clone()
            .or_else(|| existing.and_then(|entry| entry.published.clone()))
            .unwrap_or_default(),
        description: existing
            .and_then(|entry| entry.description.clone())
            .unwrap_or_default(),
        view_count: video
            .view_count
            .or_else(|| existing.and_then(|entry| entry.view_count))
            .unwrap_or(0.0),
        length_seconds: video
            .length_seconds
            .or_else(|| existing.and_then(|entry| entry.length_seconds))
            .unwrap_or(0.0),
        watch_progress: position,
        is_watched: watched || existing.is_some_and(|entry| entry.is_watched),
    }))
}

/// The position `saveProgress` stores: whole seconds, never negative.
pub fn save_progress_position(seconds: f64) -> i64 {
    // Math.max(0, Math.floor(seconds)); a NaN floors to NaN in JavaScript
    // and Math.max keeps it, which the caller never passes.
    (seconds.floor() as i64).max(0)
}

/// One playlist as `playlists` summarizes it. `youtube_video_count` and
/// `first_youtube_video_id` already leave out other sites' media, as the
/// original filters before counting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryPlaylist {
    pub id: String,
    pub title: String,
    pub youtube_video_count: usize,
    pub first_youtube_video_id: Option<String>,
}

/// One playlist as `playlists` returns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryPlaylistSummary {
    pub id: String,
    pub title: String,
    pub video_count: usize,
    pub thumbnail: Option<String>,
    pub is_user_playlist: bool,
}

/// `playlists`: the thumbnail is the first video's, which the caller
/// builds with `thumbnailOf`.
pub fn playlist_summaries(
    playlists: &[LibraryPlaylist],
    thumbnail_of: impl Fn(&str) -> String,
) -> Vec<LibraryPlaylistSummary> {
    playlists
        .iter()
        .map(|playlist| LibraryPlaylistSummary {
            id: playlist.id.clone(),
            title: playlist.title.clone(),
            video_count: playlist.youtube_video_count,
            thumbnail: playlist
                .first_youtube_video_id
                .as_deref()
                .map(&thumbnail_of),
            is_user_playlist: true,
        })
        .collect()
}

/// `playlistsContaining`: the IDs of the playlists holding the video. The
/// caller passes each playlist's ID with whether it holds the video.
pub fn playlists_containing(playlists: &[(String, bool)]) -> Vec<String> {
    playlists
        .iter()
        .filter(|(_, contains)| *contains)
        .map(|(id, _)| id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_chain_falls_back_to_the_base_language_then_english() {
        assert_eq!(fallback_locales("es-MX"), ["es"]);
        assert!(fallback_locales("de").is_empty());
        assert_eq!(message_locale_chain("es-MX"), ["es-MX", "es", "en-US"]);
        assert_eq!(raw_message(&[None, Some("Hola"), None], "Hello"), "Hola");
        assert_eq!(raw_message(&[None, None], "Hello"), "Hello");
    }

    #[test]
    fn profiles_name_the_main_profile_and_mark_the_active_one() {
        let profiles = vec![
            LibraryProfile {
                id: MAIN_PROFILE_ID.to_string(),
                name: "stored".to_string(),
                bg_color: "#000".to_string(),
                text_color: "#fff".to_string(),
            },
            LibraryProfile {
                id: "p1".to_string(),
                name: "Music".to_string(),
                bg_color: "#111".to_string(),
                text_color: "#eee".to_string(),
            },
        ];
        let summaries = profile_summaries(&profiles, Some("p1"), "All Channels");
        assert_eq!(summaries[0].name, "All Channels");
        assert!(!summaries[0].is_active);
        assert_eq!(summaries[1].name, "Music");
        assert!(summaries[1].is_active);
    }

    #[test]
    fn subscriptions_sort_by_name_and_fix_thumbnails() {
        let channels = vec![
            LibraryChannel {
                id: "b".to_string(),
                name: "Beta".to_string(),
                thumbnail: Some("//yt3.example/b.jpg".to_string()),
                handle: None,
            },
            LibraryChannel {
                id: "a".to_string(),
                name: "Alpha".to_string(),
                thumbnail: None,
                handle: Some("@alpha".to_string()),
            },
        ];
        let sorted = subscription_summaries(&channels, |a, b| a.cmp(b));
        assert_eq!(sorted[0].id, "a");
        assert_eq!(
            sorted[1].thumbnail.as_deref(),
            Some("https://yt3.example/b.jpg")
        );
    }

    #[test]
    fn feed_refresh_and_kept_indexes_follow_the_source() {
        assert!(feed_needs_refresh(true, 5));
        assert!(feed_needs_refresh(false, 0));
        assert!(!feed_needs_refresh(false, 5));
        assert_eq!(kept_indexes(&[true, false, true, true], 2), [0, 2]);
    }

    #[test]
    fn save_progress_decides_skip_position_or_full_entry() {
        let video = SaveProgressVideo {
            id: "v1".to_string(),
            title: "Title".to_string(),
            ..SaveProgressVideo::default()
        };
        assert_eq!(
            save_progress_action(false, &video, None, 10.0, false, false, false),
            SaveProgressAction::Skip
        );
        let existing = SaveProgressExisting {
            author: Some("Author".to_string()),
            is_watched: false,
            ..SaveProgressExisting::default()
        };
        assert_eq!(
            save_progress_action(true, &video, Some(&existing), 10.9, false, true, false),
            SaveProgressAction::UpdatePosition {
                position: 10,
                periodic: true
            }
        );
        // Reaching the threshold marks it watched and writes the full entry.
        match save_progress_action(true, &video, Some(&existing), 95.0, false, false, true) {
            SaveProgressAction::UpdateHistory(entry) => {
                assert!(entry.is_watched);
                assert_eq!(entry.author, "Author");
                assert_eq!(entry.watch_progress, 95);
            }
            other => panic!("expected a full entry, got {other:?}"),
        }
        assert_eq!(save_progress_position(-3.0), 0);
    }

    #[test]
    fn playlists_summarize_and_find_containing() {
        let playlists = vec![
            LibraryPlaylist {
                id: "pl1".to_string(),
                title: "Watch later".to_string(),
                youtube_video_count: 2,
                first_youtube_video_id: Some("v1".to_string()),
            },
            LibraryPlaylist {
                id: "pl2".to_string(),
                title: "Empty".to_string(),
                youtube_video_count: 0,
                first_youtube_video_id: None,
            },
        ];
        let summaries = playlist_summaries(&playlists, |video_id| format!("thumb:{video_id}"));
        assert_eq!(summaries[0].thumbnail.as_deref(), Some("thumb:v1"));
        assert!(summaries[0].is_user_playlist);
        assert_eq!(summaries[1].thumbnail, None);
        assert_eq!(
            playlists_containing(&[("pl1".to_string(), true), ("pl2".to_string(), false)]),
            ["pl1"]
        );
    }
}
