//! Finding deleted or private videos in a playlist, ported from
//! `src/renderer/helpers/playlist-dead-videos.js` (with the
//! `describesVideo`, `getPlayabilityReasonText`, and
//! `isRegionRestrictedReason` helpers it imports from
//! `src/removedVideos.js`). The unit tests below mirror
//! `tests/unit/playlist-dead-videos.test.mjs`.
//!
//! The scan checks each video once but returns the exact playlist items
//! present when it began. The original checks three videos at a time; here
//! the caller-supplied check runs one video at a time, which changes only
//! timing, not the result, progress counts, or cancellation behavior.

use std::collections::BTreeSet;

/// The texts of a raw `playabilityStatus` error screen that say why
/// YouTube can't play a video.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ErrorScreen {
    #[default]
    None,
    Message {
        reason_simple_text: Option<String>,
        reason_runs: Vec<String>,
        subreason_simple_text: Option<String>,
        subreason_runs: Vec<String>,
    },
    Interstitial {
        title: Option<String>,
        description: Option<String>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayabilityStatus {
    pub status: Option<String>,
    pub reason: Option<String>,
    pub error_screen: ErrorScreen,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayerResponse {
    /// `videoDetails.videoId`, when the response describes a video.
    pub video_id: Option<String>,
    pub playability_status: Option<PlayabilityStatus>,
    /// Whether `microformat.playerMicroformatRenderer` is present.
    pub has_microformat: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvidiousResponse {
    pub video_id: Option<String>,
    pub error: Option<String>,
}

/// Whether a reason says that the video is blocked in the viewer's country.
pub fn is_region_restricted_reason(reason: &str) -> bool {
    ["in your country", "in your region", "in your location"]
        .iter()
        .any(|phrase| contains_phrase(reason, phrase))
}

pub fn get_playability_reason_text(playability: Option<&PlayabilityStatus>) -> String {
    let mut texts: Vec<&str> = Vec::new();
    if let Some(playability) = playability {
        if let Some(reason) = &playability.reason {
            texts.push(reason);
        }
        match &playability.error_screen {
            ErrorScreen::None => {}
            ErrorScreen::Message {
                reason_simple_text,
                reason_runs,
                subreason_simple_text,
                subreason_runs,
            } => {
                if let Some(text) = reason_simple_text {
                    texts.push(text);
                }
                texts.extend(reason_runs.iter().map(String::as_str));
                if let Some(text) = subreason_simple_text {
                    texts.push(text);
                }
                texts.extend(subreason_runs.iter().map(String::as_str));
            }
            ErrorScreen::Interstitial { title, description } => {
                if let Some(text) = title {
                    texts.push(text);
                }
                if let Some(text) = description {
                    texts.push(text);
                }
            }
        }
    }
    texts.join(" ")
}

pub fn describes_video(response: &PlayerResponse, video_id: &str) -> bool {
    let status = response
        .playability_status
        .as_ref()
        .and_then(|status| status.status.as_deref());
    response.video_id.as_deref() == Some(video_id)
        && (matches!(status, Some("OK") | Some("LIVE_STREAM_OFFLINE")) || response.has_microformat)
}

/// Case-insensitive phrase search on word boundaries, like the original's
/// `\bphrase\b` regular expressions. `phrase` must be lowercase.
fn contains_phrase(text: &str, phrase: &str) -> bool {
    let text = text.to_lowercase();
    let bytes = text.as_bytes();
    let mut start = 0;
    while let Some(found) = text[start..].find(phrase) {
        let at = start + found;
        let before_ok = at == 0 || !is_word_byte(bytes[at - 1]);
        let end = at + phrase.len();
        let after_ok = end == bytes.len() || !is_word_byte(bytes[end]);
        if before_ok && after_ok {
            return true;
        }
        start = at + 1;
    }
    false
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn is_unavailable_reason(reason: &str) -> bool {
    [
        "private video",
        "video is private",
        "video deleted",
        "video is deleted",
        "video has been deleted",
        "video removed",
        "video is removed",
        "video has been removed",
        "video does not exist",
        "account associated with this video has been terminated",
    ]
    .iter()
    .any(|phrase| contains_phrase(reason, phrase))
}

/// Only deleted, private, or terminated-account responses are dead. A
/// refusal to play the video doesn't make it dead, and a region block
/// leaves it uncertain, which is an error.
pub fn is_unavailable_player_response(
    response: &PlayerResponse,
    video_id: &str,
) -> Result<bool, String> {
    let status = response.playability_status.as_ref();
    let reason = get_playability_reason_text(status);
    if describes_video(response, video_id) && !is_region_restricted_reason(&reason) {
        return Ok(false);
    }
    if is_unavailable_reason(&reason) {
        return Ok(true);
    }
    let detail = if !reason.is_empty() {
        reason
    } else {
        status
            .and_then(|status| status.status.clone())
            .unwrap_or_else(|| "unknown response".to_string())
    };
    Err(format!("Could not determine video availability: {detail}"))
}

pub fn is_unavailable_invidious_response(
    response: &InvidiousResponse,
    video_id: &str,
) -> Result<bool, String> {
    if response.video_id.as_deref() == Some(video_id) {
        return Ok(false);
    }
    if is_unavailable_reason(response.error.as_deref().unwrap_or_default()) {
        return Ok(true);
    }
    Err(format!(
        "Could not determine video availability: {}",
        response.error.as_deref().unwrap_or("unknown response")
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistItem {
    pub video_id: String,
    pub playlist_item_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanProgress {
    pub checked: usize,
    pub total: usize,
    pub uncertain: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadPlaylistItems {
    pub item_ids: BTreeSet<String>,
    pub uncertain: usize,
}

/// The error a cancelled scan returns instead of a partial deletion set.
pub const ABORT_ERROR: &str = "AbortError";

/// Checks each distinct video once. Uncertain videos (the check failed)
/// are kept and counted; duplicate playlist entries of a dead video are
/// all returned.
pub fn find_dead_playlist_items(
    videos: &[PlaylistItem],
    mut check_video: impl FnMut(&str) -> Result<bool, String>,
    is_aborted: impl Fn() -> bool,
    mut on_progress: impl FnMut(ScanProgress),
) -> Result<DeadPlaylistItems, String> {
    let mut ids: Vec<&str> = Vec::new();
    for video in videos {
        if !ids.contains(&video.video_id.as_str()) {
            ids.push(&video.video_id);
        }
    }
    let mut dead_ids: BTreeSet<&str> = BTreeSet::new();
    let mut uncertain = 0;
    for (index, video_id) in ids.iter().enumerate() {
        if is_aborted() {
            break;
        }
        match check_video(video_id) {
            Ok(true) => {
                dead_ids.insert(video_id);
            }
            Ok(false) => {}
            Err(_) => {
                if is_aborted() {
                    break;
                }
                uncertain += 1;
            }
        }
        on_progress(ScanProgress {
            checked: index + 1,
            total: ids.len(),
            uncertain,
        });
    }
    if is_aborted() {
        return Err(ABORT_ERROR.to_string());
    }
    Ok(DeadPlaylistItems {
        item_ids: videos
            .iter()
            .filter(|video| dead_ids.contains(video.video_id.as_str()))
            .map(|video| video.playlist_item_id.clone())
            .collect(),
        uncertain,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn player(status: &str, reason: &str) -> PlayerResponse {
        PlayerResponse {
            playability_status: Some(PlayabilityStatus {
                status: Some(status.to_string()),
                reason: Some(reason.to_string()),
                error_screen: ErrorScreen::None,
            }),
            ..Default::default()
        }
    }

    fn described(status: &str, reason: Option<&str>) -> PlayerResponse {
        PlayerResponse {
            video_id: Some("a".to_string()),
            playability_status: Some(PlayabilityStatus {
                status: Some(status.to_string()),
                reason: reason.map(str::to_string),
                error_screen: ErrorScreen::None,
            }),
            has_microformat: true,
        }
    }

    #[test]
    fn only_deleted_private_or_terminated_account_responses_are_treated_as_dead() {
        assert_eq!(
            is_unavailable_player_response(&player("LOGIN_REQUIRED", "Private video"), "a"),
            Ok(true)
        );
        assert_eq!(
            is_unavailable_player_response(&player("ERROR", "This video has been deleted"), "a"),
            Ok(true)
        );
        assert_eq!(
            is_unavailable_player_response(&described("OK", None), "a"),
            Ok(false)
        );
        assert!(is_unavailable_player_response(
            &player("LOGIN_REQUIRED", "Sign in to confirm you are not a bot"),
            "a"
        )
        .is_err());
        // YouTube refuses to play videos to sessions without a PO token, but
        // still describes them.
        assert_eq!(
            is_unavailable_player_response(
                &described("UNPLAYABLE", Some("The page needs to be reloaded.")),
                "a"
            ),
            Ok(false)
        );
        assert!(is_unavailable_player_response(
            &described(
                "UNPLAYABLE",
                Some("The uploader has not made this video available in your country")
            ),
            "a"
        )
        .is_err());
        let invidious = |error: &str| InvidiousResponse {
            video_id: None,
            error: Some(error.to_string()),
        };
        assert_eq!(
            is_unavailable_invidious_response(&invidious("This video has been removed"), "a"),
            Ok(true)
        );
        assert!(is_unavailable_invidious_response(&invidious("Rate limited"), "a").is_err());
        assert!(is_unavailable_player_response(
            &player("ERROR", "This video is not available in your country"),
            "a"
        )
        .is_err());
        assert!(is_unavailable_invidious_response(
            &invidious("This video is not available in your country"),
            "a"
        )
        .is_err());
        assert!(
            is_unavailable_player_response(&player("ERROR", "Video unavailable"), "a").is_err()
        );
        // YouTube's current error screen has the explanation in its
        // description.
        let interstitial = |description: &str| PlayerResponse {
            playability_status: Some(PlayabilityStatus {
                status: Some("ERROR".to_string()),
                reason: Some("Video unavailable".to_string()),
                error_screen: ErrorScreen::Interstitial {
                    title: Some("Video unavailable".to_string()),
                    description: Some(description.to_string()),
                },
            }),
            ..Default::default()
        };
        assert_eq!(
            is_unavailable_player_response(
                &interstitial("This video is no longer available because the YouTube account associated with this video has been terminated."),
                "a"
            ),
            Ok(true)
        );
        let mut unplayable =
            interstitial("The uploader has not made this video available in your country");
        unplayable.playability_status.as_mut().unwrap().status = Some("UNPLAYABLE".to_string());
        assert!(is_unavailable_player_response(&unplayable, "a").is_err());
        assert!(
            is_unavailable_invidious_response(&invidious("This video is unavailable"), "a")
                .is_err()
        );
    }

    fn item(video_id: &str, playlist_item_id: &str) -> PlaylistItem {
        PlaylistItem {
            video_id: video_id.to_string(),
            playlist_item_id: playlist_item_id.to_string(),
        }
    }

    #[test]
    fn scan_keeps_uncertain_videos_and_includes_duplicate_playlist_entries() {
        let videos = [
            item("dead", "first"),
            item("live", "second"),
            item("dead", "third"),
            item("unknown", "fourth"),
        ];
        let mut calls: Vec<String> = Vec::new();
        let result = find_dead_playlist_items(
            &videos,
            |id| {
                calls.push(id.to_string());
                if id == "unknown" {
                    Err("Network failed".to_string())
                } else {
                    Ok(id == "dead")
                }
            },
            || false,
            |_| {},
        )
        .unwrap();

        calls.sort();
        assert_eq!(calls, ["dead", "live", "unknown"]);
        assert_eq!(
            result.item_ids,
            BTreeSet::from(["first".to_string(), "third".to_string()])
        );
        assert_eq!(result.uncertain, 1);
    }

    #[test]
    fn cancelled_scans_cannot_return_a_partial_deletion_set() {
        let aborted = Cell::new(false);
        let result = find_dead_playlist_items(
            &[item("dead", "first")],
            |_| {
                aborted.set(true);
                Ok(true)
            },
            || aborted.get(),
            |_| {},
        );
        assert_eq!(result, Err(ABORT_ERROR.to_string()));
    }
}
