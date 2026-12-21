//! Invidious export import, ported from
//! `src/renderer/helpers/import/invidious.js` (with the shared
//! `records.js` / `sharedUtils.js` helpers it uses).
//! The unit tests below mirror `tests/unit/invidious-import.test.mjs`.
//!
//! Invidious's "Export data as JSON" file holds video IDs only: the watch
//! history oldest first, and playlists in their saved order. The imported
//! entries use the ID as their title, so the History and Playlists repair
//! actions find them and load their metadata.

/// A YouTube video ID, without anything around it: the JavaScript
/// `/^[\w-]{11}$/`.
pub fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// One playlist of an export, as far as the converter reads it. `None`
/// fields are missing or of the wrong type; a `None` video is an entry
/// that is not a string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvidiousPlaylist<'a> {
    /// Whether the entry is an object at all (`isRecord`).
    pub is_record: bool,
    pub title: Option<&'a str>,
    pub description: Option<&'a str>,
    /// `None` when `videos` is missing or not an array.
    pub videos: Option<&'a [Option<&'a str>]>,
}

/// An export file, as far as the converters read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvidiousData<'a> {
    /// An object that isn't an array, such as parsed JSON.
    Record {
        /// `None` when `watch_history` is missing or not an array; a
        /// `None` entry is not a string.
        watch_history: Option<&'a [Option<&'a str>]>,
        /// `None` when `playlists` is missing or not an array.
        playlists: Option<&'a [InvidiousPlaylist<'a>]>,
    },
    /// Anything else: an array, a string, `null`, …
    NotRecord,
}

/// What a converter returns: the records to save, how many entries were
/// left out for lacking data, and the file keys the import ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportResult<T> {
    pub records: Vec<T>,
    pub skipped: usize,
    pub unknown_keys: Vec<String>,
}

fn import_result<T>(records: Vec<T>, skipped: usize) -> ImportResult<T> {
    ImportResult {
        records,
        skipped,
        unknown_keys: Vec::new(),
    }
}

/// Made-up times one millisecond apart that end at `now`, for exports that
/// keep their order but no times. Sorting by them keeps that order,
/// newest last.
fn spaced_time(count: usize, now: i64, index: usize) -> i64 {
    now - (count as i64 - 1 - index as i64)
}

/// A watch history record. Other apps save less than OpenTubeX, so the
/// fields they lack get defaults: a watched video, titled with its ID,
/// which the History page's repair action replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRecord {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub published: i64,
    pub time_watched: i64,
    pub description: String,
    pub length_seconds: Option<i64>,
    pub watch_progress: i64,
    pub is_watched: bool,
    pub is_live: bool,
    pub record_type: &'static str,
}

fn history_record(video_id: &str, time_watched: i64) -> HistoryRecord {
    HistoryRecord {
        video_id: video_id.to_owned(),
        title: video_id.to_owned(),
        author: String::new(),
        author_id: String::new(),
        published: 0,
        time_watched,
        description: String::new(),
        length_seconds: None,
        watch_progress: 0,
        is_watched: true,
        is_live: false,
        record_type: "video",
    }
}

pub fn is_invidious_watch_history_export(data: &InvidiousData) -> bool {
    matches!(
        data,
        InvidiousData::Record {
            watch_history: Some(_),
            ..
        }
    )
}

pub fn is_invidious_playlists_export(data: &InvidiousData) -> bool {
    is_invidious_watch_history_export(data)
        && matches!(
            data,
            InvidiousData::Record {
                playlists: Some(_),
                ..
            }
        )
}

/// Convert the watch history. `now` is the JavaScript `Date.now()`
/// default, passed in by the caller.
pub fn convert_invidious_watch_history(
    data: &InvidiousData,
    now: i64,
) -> ImportResult<HistoryRecord> {
    let InvidiousData::Record {
        watch_history: Some(history),
        ..
    } = data
    else {
        return import_result(Vec::new(), 0);
    };
    let mut records: Vec<HistoryRecord> = Vec::new();
    let mut skipped = 0;
    // Invidious has no watch times; spacing them keeps the newest last
    // entry on top. A repeated ID moves to its newest position, as with
    // the JavaScript `Map` delete-then-set.
    for (index, video_id) in history.iter().enumerate() {
        let Some(video_id) = video_id.filter(|id| is_video_id(id)) else {
            skipped += 1;
            continue;
        };
        records.retain(|record| record.video_id != video_id);
        records.push(history_record(
            video_id,
            spaced_time(history.len(), now, index),
        ));
    }
    import_result(records, skipped)
}

/// One video of an imported playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistVideo {
    pub video_id: String,
    pub title: String,
    pub length_seconds: i64,
    pub time_added: i64,
}

/// One imported playlist. An empty description is `None`, so it must not
/// replace the one of a saved playlist with this name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistRecord {
    pub playlist_name: String,
    pub description: Option<String>,
    pub videos: Vec<PlaylistVideo>,
}

/// Convert the playlists. Invalid entries are skipped (the JavaScript
/// also logs a warning for each); `now` is its `Date.now()` default.
pub fn convert_invidious_playlists(data: &InvidiousData, now: i64) -> ImportResult<PlaylistRecord> {
    let InvidiousData::Record {
        playlists: Some(playlists),
        ..
    } = data
    else {
        return import_result(Vec::new(), 0);
    };
    let mut records = Vec::new();
    let mut skipped = 0;
    for playlist in *playlists {
        // Invidious only saves titled playlists of valid video IDs, so
        // anything else was edited by hand.
        let (Some(title), Some(videos)) = (playlist.title, playlist.videos) else {
            skipped += 1;
            continue;
        };
        if !playlist.is_record || title.trim().is_empty() {
            skipped += 1;
            continue;
        }
        let video_ids: Vec<&str> = videos
            .iter()
            .filter_map(|video| video.filter(|id| is_video_id(id)))
            .collect();
        // Spaced add times keep the saved order when sorting by date added.
        records.push(PlaylistRecord {
            playlist_name: title.to_owned(),
            description: playlist
                .description
                .filter(|description| !description.trim().is_empty())
                .map(str::to_owned),
            videos: video_ids
                .iter()
                .enumerate()
                .map(|(index, video_id)| PlaylistVideo {
                    video_id: (*video_id).to_owned(),
                    title: (*video_id).to_owned(),
                    length_seconds: 0,
                    time_added: spaced_time(video_ids.len(), now, index),
                })
                .collect(),
        });
    }
    import_result(records, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYLISTS: &[InvidiousPlaylist] = &[
        InvidiousPlaylist {
            is_record: true,
            title: Some("Music"),
            description: Some("Songs"),
            videos: Some(&[Some("ccccccccccc"), Some("bad"), Some("ddddddddddd")]),
        },
        InvidiousPlaylist {
            is_record: true,
            title: Some("Empty"),
            description: Some(""),
            videos: Some(&[]),
        },
        InvidiousPlaylist {
            is_record: true,
            title: Some(" "),
            description: Some(""),
            videos: Some(&[Some("eeeeeeeeeee")]),
        },
    ];

    fn export_data() -> InvidiousData<'static> {
        InvidiousData::Record {
            watch_history: Some(&[
                Some("aaaaaaaaaaa"),
                Some("not a video"),
                Some("bbbbbbbbbbb"),
                Some("aaaaaaaaaaa"),
            ]),
            playlists: Some(PLAYLISTS),
        }
    }

    #[test]
    fn invidious_exports_are_recognized_by_their_watch_history() {
        assert!(is_invidious_watch_history_export(&export_data()));
        assert!(is_invidious_playlists_export(&export_data()));
        let empty_history = InvidiousData::Record {
            watch_history: Some(&[]),
            playlists: Some(PLAYLISTS),
        };
        assert!(is_invidious_playlists_export(&empty_history));
        // LibreTube backups also have playlists, but no `watch_history`.
        let libretube = InvidiousData::Record {
            watch_history: None,
            playlists: Some(&[]),
        };
        assert!(!is_invidious_playlists_export(&libretube));
        assert!(!is_invidious_watch_history_export(
            &InvidiousData::NotRecord
        ));
    }

    #[test]
    fn watch_history_keeps_its_newest_last_entry_on_top() {
        let result = convert_invidious_watch_history(&export_data(), 1000);
        assert_eq!(result.skipped, 1);
        let summary: Vec<(&str, i64)> = result
            .records
            .iter()
            .map(|record| (record.video_id.as_str(), record.time_watched))
            .collect();
        assert_eq!(summary, [("bbbbbbbbbbb", 999), ("aaaaaaaaaaa", 1000)]);
        // The export has no details, which the history repair must load:
        // every record is watched and titled with its own ID, with no
        // author, publish time or length.
        assert!(result.records.iter().all(|record| record.is_watched
            && record.title == record.video_id
            && record.author.is_empty()
            && record.author_id.is_empty()
            && record.published == 0
            && record.length_seconds.is_none()));
    }

    #[test]
    fn playlists_keep_their_order_and_skip_invalid_entries() {
        let result = convert_invidious_playlists(&export_data(), 1000);
        assert_eq!(result.skipped, 1);
        assert_eq!(
            result.records,
            [
                PlaylistRecord {
                    playlist_name: "Music".to_owned(),
                    description: Some("Songs".to_owned()),
                    videos: vec![
                        PlaylistVideo {
                            video_id: "ccccccccccc".to_owned(),
                            title: "ccccccccccc".to_owned(),
                            length_seconds: 0,
                            time_added: 999,
                        },
                        PlaylistVideo {
                            video_id: "ddddddddddd".to_owned(),
                            title: "ddddddddddd".to_owned(),
                            length_seconds: 0,
                            time_added: 1000,
                        },
                    ],
                },
                PlaylistRecord {
                    playlist_name: "Empty".to_owned(),
                    description: None,
                    videos: Vec::new(),
                },
            ]
        );
        // Every imported video is titled with its ID, which the playlist
        // repair must load.
        assert!(result
            .records
            .iter()
            .flat_map(|playlist| &playlist.videos)
            .all(|video| video.title == video.video_id));
    }

    #[test]
    fn non_string_entries_are_skipped() {
        let data = InvidiousData::Record {
            watch_history: Some(&[None, Some("aaaaaaaaaaa")]),
            playlists: Some(&[InvidiousPlaylist {
                is_record: false,
                title: Some("Music"),
                description: None,
                videos: Some(&[]),
            }]),
        };
        let history = convert_invidious_watch_history(&data, 1000);
        assert_eq!(history.skipped, 1);
        assert_eq!(history.records.len(), 1);
        let playlists = convert_invidious_playlists(&data, 1000);
        assert_eq!(playlists.skipped, 1);
        assert!(playlists.records.is_empty());
    }
}
