//! Playlist metadata repair, ported from `src/playlistRepair.js` on top of
//! [`crate::history_repair`]. Fields are `Option`s as there: `None` is an
//! absent, `null`, or `undefined` value. Playlist fields other than the ID
//! and videos (name, description, timestamps) are not represented, so a
//! repair update cannot touch them; the datastore layer that loads and
//! saves playlists, and the renderer's reactive lookup helper, are not
//! ported here.

use std::collections::HashMap;

use crate::history_repair::{
    history_repair_patch, is_video_id, needs_history_repair, HistoryRecord, HistoryRepairPatch,
};

/// A video entry in a playlist: the history fields plus its playlist
/// context. `live_now: None` also stands in for a present-but-`null`
/// `liveNow`, which the JavaScript `Object.hasOwn` check would treat as
/// present.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaylistVideo {
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub description: Option<String>,
    /// Milliseconds since the epoch.
    pub published: Option<f64>,
    pub length_seconds: Option<f64>,
    pub is_station: Option<bool>,
    pub is_live: Option<bool>,
    pub live_now: Option<bool>,
    pub is_upcoming: Option<bool>,
    pub playlist_item_id: Option<String>,
}

impl PlaylistVideo {
    fn history_record(&self) -> HistoryRecord {
        HistoryRecord {
            video_id: self.video_id.clone(),
            title: self.title.clone(),
            author: self.author.clone(),
            author_id: self.author_id.clone(),
            description: self.description.clone(),
            published: self.published,
            length_seconds: self.length_seconds,
            is_station: self.is_station,
            is_live: self.is_live,
            live_now: self.live_now,
            is_upcoming: self.is_upcoming,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Playlist {
    pub id: Option<String>,
    pub videos: Vec<PlaylistVideo>,
}

pub fn needs_playlist_repair(video: &PlaylistVideo) -> bool {
    needs_history_repair(&video.history_record())
        || (video.is_station != Some(true)
            && video.video_id.as_deref().is_some_and(is_video_id)
            && video.title.is_some()
            && video.title == video.video_id)
}

/// Each incomplete video once, in first-seen order, across all playlists.
pub fn playlist_repair_records(playlists: &[Playlist]) -> Vec<&PlaylistVideo> {
    let mut records: Vec<&PlaylistVideo> = Vec::new();
    for playlist in playlists {
        for video in &playlist.videos {
            if needs_playlist_repair(video)
                && !records
                    .iter()
                    .any(|record| record.video_id == video.video_id)
            {
                records.push(video);
            }
        }
    }
    records
}

pub fn playlist_repair_patch(
    video: &PlaylistVideo,
    metadata: &HistoryRecord,
) -> Option<HistoryRepairPatch> {
    if !needs_playlist_repair(video) {
        return None;
    }
    let mut record = video.history_record();
    if record.title.is_some() && record.title == record.video_id {
        record.title = Some(String::new());
    }
    let mut patch = history_repair_patch(&record, metadata)?;
    patch.description = None;
    patch.pending_duration_repair = None;
    if video.live_now.is_none() {
        patch.live_now = None;
    }
    patch.has_changes().then_some(patch)
}

/// The fields one repair change sets, or the values they replace. `None`
/// is an absent key; in `previous` that is also how a missing value
/// survives IPC serialization.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaylistRepairFields {
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub description: Option<String>,
    pub published: Option<f64>,
    pub length_seconds: Option<f64>,
    pub is_live: Option<bool>,
    pub live_now: Option<bool>,
    pub is_upcoming: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaylistRepairChange {
    pub video_id: Option<String>,
    pub playlist_item_id: Option<String>,
    pub fields: PlaylistRepairFields,
    pub previous: PlaylistRepairFields,
}

/// A conditional repair update for one playlist, by playlist ID.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaylistRepairUpdate {
    pub id: Option<String>,
    pub changes: Vec<PlaylistRepairChange>,
}

/// Apply a repair update in place. A field is only written when the
/// current value still equals the value the repair saw, so a newer edit
/// or a duplicate delivery is not overwritten. An update for a playlist
/// that no longer exists does nothing and cannot recreate it.
pub fn apply_playlist_repair_update(playlists: &mut [Playlist], update: &PlaylistRepairUpdate) {
    let Some(playlist) = playlists.iter_mut().find(|item| item.id == update.id) else {
        return;
    };
    let mut changes_by_id: HashMap<Option<&str>, Vec<&PlaylistRepairChange>> = HashMap::new();
    for change in &update.changes {
        changes_by_id
            .entry(change.video_id.as_deref())
            .or_default()
            .push(change);
    }
    for video in &mut playlist.videos {
        let Some(changes) = changes_by_id.get(&video.video_id.as_deref()) else {
            continue;
        };
        for change in changes {
            if change.playlist_item_id.is_some()
                && video.playlist_item_id != change.playlist_item_id
            {
                continue;
            }
            apply_field(
                &mut video.title,
                &change.fields.title,
                &change.previous.title,
            );
            apply_field(
                &mut video.author,
                &change.fields.author,
                &change.previous.author,
            );
            apply_field(
                &mut video.author_id,
                &change.fields.author_id,
                &change.previous.author_id,
            );
            apply_field(
                &mut video.description,
                &change.fields.description,
                &change.previous.description,
            );
            apply_number(
                &mut video.published,
                change.fields.published,
                change.previous.published,
            );
            apply_number(
                &mut video.length_seconds,
                change.fields.length_seconds,
                change.previous.length_seconds,
            );
            apply_field(
                &mut video.is_live,
                &change.fields.is_live,
                &change.previous.is_live,
            );
            apply_field(
                &mut video.live_now,
                &change.fields.live_now,
                &change.previous.live_now,
            );
            apply_field(
                &mut video.is_upcoming,
                &change.fields.is_upcoming,
                &change.previous.is_upcoming,
            );
        }
    }
}

fn apply_field<T: Clone + PartialEq>(
    current: &mut Option<T>,
    value: &Option<T>,
    previous: &Option<T>,
) {
    if value.is_some() && current == previous {
        *current = value.clone();
    }
}

/// Like [`apply_field`], with the JavaScript `Object.is` number equality:
/// `NaN` equals `NaN`, and `0` does not equal `-0`.
fn apply_number(current: &mut Option<f64>, value: Option<f64>, previous: Option<f64>) {
    let unchanged = match (*current, previous) {
        (None, None) => true,
        (Some(current), Some(previous)) => {
            (current == previous
                && (current != 0.0 || current.is_sign_positive() == previous.is_sign_positive()))
                || (current.is_nan() && previous.is_nan())
        }
        _ => false,
    };
    if value.is_some() && unchanged {
        *current = value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video() -> PlaylistVideo {
        PlaylistVideo {
            video_id: Some("abcdefghijk".into()),
            title: Some("Imported title".into()),
            author: Some(String::new()),
            author_id: Some(String::new()),
            published: Some(0.0),
            length_seconds: Some(0.0),
            playlist_item_id: Some("first".into()),
            ..Default::default()
        }
    }

    fn metadata() -> HistoryRecord {
        HistoryRecord {
            video_id: Some("abcdefghijk".into()),
            title: Some("Fetched title".into()),
            author: Some("Channel".into()),
            author_id: Some("UCchannel".into()),
            description: Some("Details".into()),
            published: Some(100.0),
            length_seconds: Some(120.0),
            is_live: Some(false),
            is_upcoming: Some(false),
            ..Default::default()
        }
    }

    #[test]
    fn selects_incomplete_videos_once_and_excludes_other_sources() {
        let playlists = vec![
            Playlist {
                videos: vec![
                    video(),
                    PlaylistVideo {
                        playlist_item_id: Some("duplicate".into()),
                        ..video()
                    },
                    PlaylistVideo {
                        video_id: Some("twitch:123".into()),
                        ..Default::default()
                    },
                    PlaylistVideo {
                        is_station: Some(true),
                        ..video()
                    },
                ],
                ..Default::default()
            },
            Playlist {
                videos: vec![video()],
                ..Default::default()
            },
        ];
        assert_eq!(playlist_repair_records(&playlists), vec![&video()]);
    }

    #[test]
    fn fills_metadata_without_history_only_fields() {
        let patch = playlist_repair_patch(&video(), &metadata()).unwrap();
        assert_eq!(patch.title, None);
        assert_eq!(patch.author_id.as_deref(), Some("UCchannel"));
        assert_eq!(patch.description, None);
        assert_eq!(patch.live_now, None);
        assert_eq!(patch.pending_duration_repair, None);
    }

    #[test]
    fn clears_existing_live_now_once_video_becomes_recording() {
        let recorded = PlaylistVideo {
            title: Some("Fetched title".into()),
            author: Some("Channel".into()),
            author_id: Some("UCchannel".into()),
            published: Some(100.0),
            length_seconds: Some(120.0),
            live_now: Some(true),
            playlist_item_id: Some("recorded".into()),
            ..video()
        };
        assert!(needs_playlist_repair(&recorded));
        let patch = playlist_repair_patch(&recorded, &metadata()).unwrap();
        assert_eq!(patch.live_now, Some(false));
        assert!(!needs_playlist_repair(&PlaylistVideo {
            live_now: patch.live_now,
            ..recorded
        }));
    }

    #[test]
    fn replaces_video_id_title_placeholders() {
        let imported = PlaylistVideo {
            title: Some("abcdefghijk".into()),
            author: Some("Channel".into()),
            author_id: Some("UCchannel".into()),
            published: Some(100.0),
            length_seconds: Some(120.0),
            is_live: Some(false),
            is_upcoming: Some(false),
            ..video()
        };
        assert!(needs_playlist_repair(&imported));
        assert_eq!(
            playlist_repair_patch(&imported, &metadata()).unwrap().title,
            Some("Fetched title".into())
        );
        let playlists = [Playlist {
            videos: vec![imported],
            ..Default::default()
        }];
        let records = playlist_repair_records(&playlists);
        assert_eq!(records.len(), 1);
    }

    #[test]
    fn verifies_saved_durations_like_history_repair() {
        let patch = playlist_repair_patch(
            &PlaylistVideo {
                length_seconds: Some(999.0),
                ..video()
            },
            &metadata(),
        )
        .unwrap();
        assert_eq!(patch.length_seconds, Some(120.0));
        assert_eq!(patch.pending_duration_repair, None);
    }

    fn change(playlist_item_id: &str, previous_author: &str) -> PlaylistRepairChange {
        PlaylistRepairChange {
            video_id: Some("abcdefghijk".into()),
            playlist_item_id: Some(playlist_item_id.into()),
            fields: PlaylistRepairFields {
                author: Some("Channel".into()),
                author_id: Some("UCchannel".into()),
                length_seconds: Some(120.0),
                ..Default::default()
            },
            previous: PlaylistRepairFields {
                author: Some(previous_author.into()),
                author_id: Some(String::new()),
                length_seconds: Some(0.0),
                ..Default::default()
            },
        }
    }

    #[test]
    fn conditional_updates_preserve_newer_fields_and_membership() {
        // The duplicate entry already has an author, so its change carries
        // no author field, as the per-entry patch generation produces.
        let mut duplicate = change("duplicate", "Existing channel");
        duplicate.fields.author = None;
        let update = PlaylistRepairUpdate {
            id: Some("selected".into()),
            changes: vec![change("first", ""), duplicate],
        };
        let mut playlists = vec![Playlist {
            id: Some("selected".into()),
            videos: vec![
                PlaylistVideo {
                    author: Some("Edited later".into()),
                    length_seconds: Some(321.0),
                    ..video()
                },
                PlaylistVideo {
                    video_id: Some("new-video".into()),
                    playlist_item_id: Some("new".into()),
                    title: Some("Added later".into()),
                    ..Default::default()
                },
                PlaylistVideo {
                    author: Some("Existing channel".into()),
                    playlist_item_id: Some("duplicate".into()),
                    ..video()
                },
            ],
        }];
        apply_playlist_repair_update(&mut playlists, &update);
        let videos = &playlists[0].videos;
        assert_eq!(
            videos
                .iter()
                .map(|video| video.playlist_item_id.as_deref())
                .collect::<Vec<_>>(),
            vec![Some("first"), Some("new"), Some("duplicate")]
        );
        assert_eq!(videos[0].author.as_deref(), Some("Edited later"));
        assert_eq!(videos[0].length_seconds, Some(321.0));
        assert_eq!(videos[0].author_id.as_deref(), Some("UCchannel"));
        assert_eq!(videos[2].author.as_deref(), Some("Existing channel"));
        // A duplicate delivery must not overwrite a later edit.
        playlists[0].videos[0].author_id = Some("Edited after repair".into());
        apply_playlist_repair_update(&mut playlists, &update);
        assert_eq!(
            playlists[0].videos[0].author_id.as_deref(),
            Some("Edited after repair")
        );
        // A late update cannot recreate a deleted playlist.
        playlists.clear();
        apply_playlist_repair_update(&mut playlists, &update);
        assert!(playlists.is_empty());
    }

    #[test]
    fn change_without_playlist_item_id_applies_to_every_occurrence() {
        let mut playlists = vec![Playlist {
            id: Some("selected".into()),
            videos: vec![
                video(),
                PlaylistVideo {
                    playlist_item_id: Some("duplicate".into()),
                    ..video()
                },
            ],
        }];
        apply_playlist_repair_update(
            &mut playlists,
            &PlaylistRepairUpdate {
                id: Some("selected".into()),
                changes: vec![PlaylistRepairChange {
                    playlist_item_id: None,
                    ..change("first", "")
                }],
            },
        );
        assert!(playlists[0]
            .videos
            .iter()
            .all(|video| video.author_id.as_deref() == Some("UCchannel")));
    }
}
