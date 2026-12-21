//! Invidious playlist pages, ported from
//! `src/renderer/helpers/api/invidious-playlists.js`.

use std::collections::HashSet;

/// The fields of an Invidious playlist entry this module reads. `index` is
/// the JavaScript number as-is, so a non-integer position keeps falling
/// back to the video ID exactly as `Number.isInteger` decides there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaylistVideo {
    pub title: String,
    pub author: String,
    pub author_id: Option<String>,
    pub video_id: Option<String>,
    pub index: Option<f64>,
}

/// Invidious includes unavailable playlist videos with no usable metadata.
/// Filtering them also prevents thumbnail requests that can stall the
/// instance.
pub fn filter_unavailable_invidious_playlist_videos(
    videos: &[PlaylistVideo],
) -> Vec<PlaylistVideo> {
    videos
        .iter()
        .filter(|video| {
            !(video.title.is_empty() && video.author.is_empty() && video.author_id.is_none())
        })
        .cloned()
        .collect()
}

fn playlist_video_identity(video: &PlaylistVideo) -> Option<String> {
    if let Some(index) = video.index {
        if index.fract() == 0.0 && index >= 0.0 {
            return Some(format!(
                "index:{}:video:{}",
                index as i64,
                video.video_id.as_deref().unwrap_or_default()
            ));
        }
    }
    match &video.video_id {
        Some(video_id) if !video_id.is_empty() => Some(format!("video:{video_id}")),
        _ => None,
    }
}

/// Invidious playlist pages overlap, so append only entries that have not
/// already appeared. Playlist position remains part of the identity because
/// a playlist can intentionally contain the same video more than once.
/// Entries with no identity are always kept.
pub fn merge_invidious_playlist_videos(
    current_videos: &[PlaylistVideo],
    next_videos: &[PlaylistVideo],
) -> Vec<PlaylistVideo> {
    let mut identities: HashSet<String> = current_videos
        .iter()
        .filter_map(playlist_video_identity)
        .collect();
    let mut merged = current_videos.to_vec();
    for video in next_videos {
        match playlist_video_identity(video) {
            None => merged.push(video.clone()),
            Some(identity) => {
                if identities.insert(identity) {
                    merged.push(video.clone());
                }
            }
        }
    }
    merged
}

/// Invidious currently advances playlist pages by at least 100 positions
/// even though responses may overlap and may contain up to 200 entries.
/// `response_video_count` is the count before unavailable entries are
/// filtered.
pub fn has_more_invidious_playlist_pages(
    video_count: i64,
    loaded_page: i64,
    loaded_video_count: i64,
    response_video_count: i64,
) -> bool {
    response_video_count > 0 && loaded_video_count < video_count && loaded_page * 100 < video_count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(title: &str, author: &str, author_id: Option<&str>) -> PlaylistVideo {
        PlaylistVideo {
            title: title.to_owned(),
            author: author.to_owned(),
            author_id: author_id.map(str::to_owned),
            ..Default::default()
        }
    }

    #[test]
    fn filters_unavailable_invidious_playlist_videos() {
        let available = video("Available video", "Channel", Some("channel-id"));
        let mut unavailable = video("", "", None);
        unavailable.video_id = Some("unavailable-video".to_owned());
        assert_eq!(
            filter_unavailable_invidious_playlist_videos(&[available.clone(), unavailable.clone()]),
            [available]
        );
        assert_eq!(
            filter_unavailable_invidious_playlist_videos(&[unavailable]),
            []
        );
    }

    #[test]
    fn keeps_playlist_videos_when_any_identifying_metadata_is_present() {
        let videos = [
            video("Untitled channel video", "", None),
            video("", "Channel", None),
            video("", "", Some("channel-id")),
        ];
        assert_eq!(
            filter_unavailable_invidious_playlist_videos(&videos),
            videos
        );
    }

    #[test]
    fn merges_overlapping_pages_by_playlist_position() {
        let at = |index: f64, video_id: &str, title: &str| PlaylistVideo {
            index: Some(index),
            video_id: Some(video_id.to_owned()),
            title: title.to_owned(),
            ..Default::default()
        };
        let first_page = [
            at(0.0, "same-video", "First occurrence"),
            at(1.0, "other-video", "Existing item"),
        ];
        let next_page = [
            at(1.0, "other-video", "Overlapping item"),
            at(2.0, "same-video", "Second occurrence"),
        ];
        assert_eq!(
            merge_invidious_playlist_videos(&first_page, &next_page),
            [
                first_page[0].clone(),
                first_page[1].clone(),
                next_page[1].clone()
            ]
        );
    }

    #[test]
    fn falls_back_to_video_ids_when_a_response_omits_positions() {
        let with_id = |video_id: &str| PlaylistVideo {
            video_id: Some(video_id.to_owned()),
            ..Default::default()
        };
        let first_page = [with_id("first-video")];
        assert_eq!(
            merge_invidious_playlist_videos(
                &first_page,
                &[with_id("first-video"), with_id("second-video")]
            ),
            [first_page[0].clone(), with_id("second-video")]
        );
        // No position and no ID: no identity, always kept, even repeated.
        let anonymous = PlaylistVideo::default();
        assert_eq!(
            merge_invidious_playlist_videos(
                &[anonymous.clone()],
                &[anonymous.clone(), anonymous.clone()]
            ),
            [anonymous.clone(), anonymous.clone(), anonymous]
        );
    }

    #[test]
    fn bounds_later_pages_by_the_invidious_page_stride() {
        assert!(has_more_invidious_playlist_pages(250, 1, 200, 200));
        assert!(!has_more_invidious_playlist_pages(250, 2, 250, 200));
        assert!(!has_more_invidious_playlist_pages(250, 3, 200, 200));
        assert!(has_more_invidious_playlist_pages(300, 1, 0, 100));
        assert!(!has_more_invidious_playlist_pages(300, 1, 100, 0));
    }
}
