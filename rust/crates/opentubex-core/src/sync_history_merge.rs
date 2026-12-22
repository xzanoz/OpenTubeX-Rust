//! Pure core of `src/renderer/helpers/sync-history-merge.js`: ID-list merge
//! with the data-loss guard, avatar normalization, local/remote video
//! conversion, and metadata enrichment.
//!
//! Caller boundary: history record storage, the full `mergeHistory` walk,
//! snapshot JSON, external-media ID detection, deletion decisions, and
//! raising the data-loss prompt stay with the caller; `merge_ids` returns
//! the guard's numbers instead of throwing. No JS unit test was mirrored;
//! tests follow the source rules.

use std::collections::BTreeSet;

pub const DEFAULT_CHANNEL_AVATAR: &str = "https://yt3.googleusercontent.com/ytc/default";
/// Released clients require a truthy uploader ID to preserve membership.
pub const UNKNOWN_SYNC_UPLOADER_ID: &str = "opentubex:unknown-uploader";
/// Emptying a list of fewer items is an ordinary edit.
pub const MIN_EMPTIED_DELETIONS: usize = 3;
/// Mass deletion: at least this many and at least half the previous list.
pub const MASS_DELETION_MIN: usize = 10;
pub const MASS_DELETION_SHARE: f64 = 0.5;

/// Deletions to apply or undo without asking, for one list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeletionDecision {
    pub confirmed: BTreeSet<String>,
    pub kept: BTreeSet<String>,
    pub remote: BTreeSet<String>,
}

#[derive(Clone, Debug, Default)]
pub struct MergeIdsOptions {
    pub allow_data_loss: bool,
    /// The list's parent is being restored; missing items are additions,
    /// except deletions the user confirmed.
    pub restored: bool,
    pub collection: String,
    pub decision: Option<DeletionDecision>,
}

/// What the JS `SyncServerDataLossError` carries, minus item names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataLoss {
    pub collection: String,
    pub deleted: usize,
    pub previous: usize,
    pub deleted_ids: Vec<String>,
}

fn is_nested(collection: &str) -> bool {
    matches!(collection, "playlistVideos" | "profileChannels")
}

/// Merge local and remote ID lists against the IDs both sides had after
/// the last sync. Once both sides have seen an item, a deletion on either
/// side wins; kept items are restored, confirmed deletions never prompt.
pub fn merge_ids(
    local_ids: &BTreeSet<String>,
    remote_ids: &BTreeSet<String>,
    previous_ids: &BTreeSet<String>,
    options: &MergeIdsOptions,
) -> Result<BTreeSet<String>, DataLoss> {
    let decision = options.decision.clone().unwrap_or_default();
    let kept = &decision.kept;
    // Another device's deletion only covers items the server no longer has.
    let mut confirmed: BTreeSet<String> = decision.confirmed.clone();
    if !options.restored {
        confirmed.extend(
            decision
                .remote
                .iter()
                .filter(|id| !remote_ids.contains(*id))
                .cloned(),
        );
    }
    let previous: BTreeSet<String> = if options.restored {
        previous_ids
            .iter()
            .filter(|id| confirmed.contains(*id))
            .cloned()
            .collect()
    } else {
        previous_ids.clone()
    };
    let merged: BTreeSet<String> = local_ids
        .union(remote_ids)
        .chain(previous.iter())
        .filter(|id| {
            if !previous.contains(*id) || kept.contains(*id) {
                local_ids.contains(*id) || remote_ids.contains(*id)
            } else {
                local_ids.contains(*id) && remote_ids.contains(*id)
            }
        })
        .cloned()
        .collect();
    // Items already missing on both sides lose nothing.
    let deleted_ids: Vec<String> = previous
        .iter()
        .filter(|id| {
            !merged.contains(*id)
                && (local_ids.contains(*id) || remote_ids.contains(*id))
                && !confirmed.contains(*id)
        })
        .cloned()
        .collect();
    let deleted = deleted_ids.len();
    let one_side_emptied = deleted >= MIN_EMPTIED_DELETIONS
        && !is_nested(&options.collection)
        && ((local_ids.is_empty() && !remote_ids.is_empty())
            || (remote_ids.is_empty() && !local_ids.is_empty()));
    let is_mass_deletion = deleted >= MASS_DELETION_MIN
        && !previous.is_empty()
        && deleted as f64 / previous.len() as f64 >= MASS_DELETION_SHARE;
    if !options.allow_data_loss && deleted > 0 && (one_side_emptied || is_mass_deletion) {
        return Err(DataLoss {
            collection: options.collection.clone(),
            deleted,
            previous: previous.len(),
            deleted_ids,
        });
    }
    Ok(merged)
}

/// The default avatar and YouTube video thumbnails are not channel avatars.
pub fn normalize_channel_avatar(avatar: Option<&str>) -> Option<&str> {
    let avatar = avatar?;
    if avatar.is_empty() || avatar == DEFAULT_CHANNEL_AVATAR || is_video_thumbnail(avatar) {
        return None;
    }
    Some(avatar)
}

fn is_video_thumbnail(url: &str) -> bool {
    let rest = url
        .strip_prefix("http://i.ytimg.com/")
        .or_else(|| url.strip_prefix("https://i.ytimg.com/"));
    match rest {
        Some(rest) => rest.starts_with("vi/") || rest.starts_with("vi_webp/"),
        None => false,
    }
}

/// The local video fields sync reads.
#[derive(Clone, Debug, Default)]
pub struct LocalVideo {
    pub video_id: String,
    pub title: Option<String>,
    pub author_id: Option<String>,
    pub author: Option<String>,
    pub author_thumbnail: Option<String>,
    pub thumbnail: Option<String>,
    pub published: Option<f64>,
    pub length_seconds: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RemoteUploader {
    pub id: String,
    pub name: String,
    pub avatar: String,
    pub verified: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RemoteVideo {
    pub id: String,
    pub title: String,
    pub upload_date: f64,
    pub uploader: RemoteUploader,
    pub thumbnail_url: String,
    pub duration: i64,
}

fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|text| !text.is_empty())
}

/// Convert a local video for the server; `None` without an ID, or without
/// an uploader unless the caller allows missing uploaders.
pub fn video_to_remote(video: &LocalVideo, allow_missing_uploader: bool) -> Option<RemoteVideo> {
    if video.video_id.is_empty() {
        return None;
    }
    let uploader_id = match non_empty(&video.author_id) {
        Some(id) if id != UNKNOWN_SYNC_UPLOADER_ID => id,
        _ => "",
    };
    if uploader_id.is_empty() && !allow_missing_uploader {
        return None;
    }
    let author = non_empty(&video.author);
    let name = if video.author_id.as_deref() == Some(UNKNOWN_SYNC_UPLOADER_ID)
        && author == Some(UNKNOWN_SYNC_UPLOADER_ID)
    {
        String::new()
    } else {
        author.unwrap_or(uploader_id).to_string()
    };
    Some(RemoteVideo {
        id: video.video_id.clone(),
        title: non_empty(&video.title)
            .unwrap_or(&video.video_id)
            .to_string(),
        upload_date: video
            .published
            .filter(|value| value.is_finite())
            .unwrap_or(0.0),
        uploader: RemoteUploader {
            id: if uploader_id.is_empty() {
                UNKNOWN_SYNC_UPLOADER_ID.to_string()
            } else {
                uploader_id.to_string()
            },
            name,
            avatar: normalize_channel_avatar(video.author_thumbnail.as_deref())
                .unwrap_or(DEFAULT_CHANNEL_AVATAR)
                .to_string(),
            verified: false,
        },
        thumbnail_url: non_empty(&video.thumbnail).map_or_else(
            || format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", video.video_id),
            str::to_string,
        ),
        duration: video
            .length_seconds
            .filter(|value| value.is_finite())
            .map_or(0, |value| value.round() as i64),
    })
}

/// Local author fields from a remote uploader; unknown stays absent.
pub fn uploader_to_local(uploader: &RemoteUploader) -> (Option<String>, Option<String>) {
    let unknown = uploader.id == UNKNOWN_SYNC_UPLOADER_ID;
    let author =
        if (unknown && uploader.name == UNKNOWN_SYNC_UPLOADER_ID) || uploader.name.is_empty() {
            None
        } else {
            Some(uploader.name.clone())
        };
    let author_id = if unknown || uploader.id.is_empty() {
        None
    } else {
        Some(uploader.id.clone())
    };
    (author, author_id)
}

fn known_text(value: &str, placeholder: &str) -> bool {
    !value.trim().is_empty() && value != placeholder
}

/// Repair missing shared fields from another copy, keeping populated
/// values; only improvements change the video, so merges cannot bounce.
pub fn enrich_sync_video(video: &RemoteVideo, source: &RemoteVideo) -> RemoteVideo {
    let mut enriched = video.clone();
    if !known_text(&enriched.title, &enriched.id) && known_text(&source.title, &source.id) {
        enriched.title.clone_from(&source.title);
    }
    if (!enriched.upload_date.is_finite() || enriched.upload_date <= 0.0)
        && source.upload_date.is_finite()
        && source.upload_date > 0.0
    {
        enriched.upload_date = source.upload_date;
    }
    if enriched.duration <= 0 && source.duration > 0 {
        enriched.duration = source.duration;
    }
    if !known_text(&enriched.uploader.id, UNKNOWN_SYNC_UPLOADER_ID)
        && known_text(&source.uploader.id, UNKNOWN_SYNC_UPLOADER_ID)
    {
        enriched.uploader.id.clone_from(&source.uploader.id);
    }
    if (!known_text(&video.uploader.name, &video.uploader.id)
        || video.uploader.name == enriched.uploader.id)
        && known_text(&source.uploader.name, &source.uploader.id)
        && enriched.uploader.id == source.uploader.id
    {
        enriched.uploader.name.clone_from(&source.uploader.name);
    }
    enriched
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|id| (*id).to_string()).collect()
    }

    fn options(collection: &str) -> MergeIdsOptions {
        MergeIdsOptions {
            collection: collection.to_string(),
            ..MergeIdsOptions::default()
        }
    }

    #[test]
    fn deletion_on_either_side_wins_after_sync() {
        let merged = merge_ids(
            &ids(&["a"]),
            &ids(&["a", "b"]),
            &ids(&["a", "b"]),
            &options("history"),
        )
        .unwrap();
        assert_eq!(merged, ids(&["a"]));
        // New on one side, never synced: kept.
        let merged = merge_ids(
            &ids(&["a", "c"]),
            &ids(&["a"]),
            &ids(&["a"]),
            &options("history"),
        )
        .unwrap();
        assert_eq!(merged, ids(&["a", "c"]));
    }

    #[test]
    fn emptied_side_prompts_unless_nested_or_allowed() {
        let previous = ids(&["a", "b", "c"]);
        let err = merge_ids(&ids(&[]), &previous, &previous, &options("history")).unwrap_err();
        assert_eq!(err.deleted, 3);
        assert_eq!(err.previous, 3);
        // Nested lists empty as an ordinary edit.
        assert!(merge_ids(&ids(&[]), &previous, &previous, &options("playlistVideos")).is_ok());
        let mut allowed = options("history");
        allowed.allow_data_loss = true;
        assert!(merge_ids(&ids(&[]), &previous, &previous, &allowed).is_ok());
        // Fewer than three is ordinary.
        assert!(merge_ids(
            &ids(&[]),
            &ids(&["a", "b"]),
            &ids(&["a", "b"]),
            &options("history")
        )
        .is_ok());
    }

    #[test]
    fn mass_deletion_prompts() {
        let previous: BTreeSet<String> = (0..20).map(|n| n.to_string()).collect();
        let local: BTreeSet<String> = (0..10).map(|n| n.to_string()).collect();
        assert!(merge_ids(&local, &previous, &previous, &options("history")).is_err());
    }

    #[test]
    fn kept_and_confirmed_decisions() {
        let mut opts = options("history");
        opts.decision = Some(DeletionDecision {
            kept: ids(&["b"]),
            confirmed: ids(&["c"]),
            remote: BTreeSet::new(),
        });
        let merged = merge_ids(
            &ids(&["a"]),
            &ids(&["a", "b"]),
            &ids(&["a", "b", "c"]),
            &opts,
        )
        .unwrap();
        assert_eq!(merged, ids(&["a", "b"]));
    }

    #[test]
    fn avatar_normalization() {
        assert_eq!(normalize_channel_avatar(None), None);
        assert_eq!(normalize_channel_avatar(Some(DEFAULT_CHANNEL_AVATAR)), None);
        assert_eq!(
            normalize_channel_avatar(Some("https://i.ytimg.com/vi_webp/x/hq.jpg")),
            None
        );
        assert_eq!(
            normalize_channel_avatar(Some("https://yt3.googleusercontent.com/abc")),
            Some("https://yt3.googleusercontent.com/abc")
        );
    }

    #[test]
    fn video_conversion_and_unknown_uploader() {
        let video = LocalVideo {
            video_id: "v1".to_string(),
            length_seconds: Some(61.6),
            ..LocalVideo::default()
        };
        assert!(video_to_remote(&video, false).is_none());
        let remote = video_to_remote(&video, true).unwrap();
        assert_eq!(remote.title, "v1");
        assert_eq!(remote.uploader.id, UNKNOWN_SYNC_UPLOADER_ID);
        assert_eq!(remote.duration, 62);
        assert_eq!(
            remote.thumbnail_url,
            "https://i.ytimg.com/vi/v1/hqdefault.jpg"
        );
        assert_eq!(uploader_to_local(&remote.uploader), (None, None));
    }

    #[test]
    fn enrich_fills_only_missing() {
        let mut video = video_to_remote(
            &LocalVideo {
                video_id: "v1".to_string(),
                author_id: Some("chan".to_string()),
                ..LocalVideo::default()
            },
            false,
        )
        .unwrap();
        let source = RemoteVideo {
            title: "Real title".to_string(),
            upload_date: 123.0,
            duration: 90,
            uploader: RemoteUploader {
                id: "chan".to_string(),
                name: "Channel".to_string(),
                avatar: DEFAULT_CHANNEL_AVATAR.to_string(),
                verified: false,
            },
            ..video.clone()
        };
        video = enrich_sync_video(&video, &source);
        assert_eq!(video.title, "Real title");
        assert_eq!(video.duration, 90);
        assert_eq!(video.uploader.name, "Channel");
        // Populated values win over the source.
        let again = enrich_sync_video(
            &video,
            &RemoteVideo {
                title: "Other".to_string(),
                ..source
            },
        );
        assert_eq!(again.title, "Real title");
    }
}
