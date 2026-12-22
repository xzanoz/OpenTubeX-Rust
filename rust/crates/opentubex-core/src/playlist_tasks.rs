//! Port of the pure decisions in `src/renderer/helpers/playlistTasks.js`.
//!
//! Caller boundary: the store, the snapshot and availability requests,
//! the abort controllers, the progress bar, toasts, and translations
//! stay with the caller. It hands in playlist fields, running-task
//! membership, progress counts, and scan results, and shows the toast
//! kind this module picks. The reactive `addingMissingVideos` set and
//! `unavailableVideoScans` map also stay with the caller; only their
//! membership and entry values are read here.

/// One playlist video, as far as these decisions read it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaylistTaskVideo {
    pub video_id: String,
    pub playlist_item_id: String,
    /// `isExternalMediaHistoryId(videoId)`, decided by the caller: media
    /// from other sites is not checked against YouTube or Invidious.
    pub external_media: bool,
}

/// Progress of a playlist load: only a known total moves the bar, and
/// the percentage never passes 100. `None` leaves the bar as it is.
pub fn load_progress_percentage(count: f64, total: f64) -> Option<f64> {
    (total > 0.0).then(|| (count / total * 100.0).min(100.0))
}

/// A failed load is reported unless the user cancelled it; either way it
/// resolves to no videos.
pub fn load_failure_is_reported(aborted: bool) -> bool {
    !aborted
}

/// Whether adding missing videos may start: the playlist needs a source
/// playlist and no run for it may already be going.
pub fn can_add_missing_videos(
    playlist_present: bool,
    source_playlist_id: Option<&str>,
    already_adding: bool,
) -> bool {
    playlist_present && source_playlist_id.is_some_and(|id| !id.is_empty()) && !already_adding
}

/// The name a finished add reports: the playlist's current name, or the
/// name from when it started if it was deleted in the meantime. An empty
/// current name is kept, as `??` only falls back on null/undefined.
pub fn reported_playlist_name<'a>(current: Option<&'a str>, started_with: &'a str) -> &'a str {
    current.unwrap_or(started_with)
}

/// Which toast a finished add shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddMissingToast {
    Updated,
    UpdateFailed,
}

pub fn add_missing_toast(saved: bool) -> AddMissingToast {
    if saved {
        AddMissingToast::Updated
    } else {
        AddMissingToast::UpdateFailed
    }
}

/// Whether an unavailable-video scan may start.
pub fn can_scan_playlist(playlist_present: bool, already_scanning: bool) -> bool {
    playlist_present && !already_scanning
}

/// The videos a scan checks: external media stays, everything else is
/// checked.
pub fn videos_to_scan(videos: &[PlaylistTaskVideo]) -> Vec<&PlaylistTaskVideo> {
    videos
        .iter()
        .filter(|video| !video.external_media)
        .collect()
}

/// The scan total: distinct video IDs, so a video listed twice is
/// checked once.
pub fn scan_total(videos: &[PlaylistTaskVideo]) -> usize {
    let mut ids: Vec<&str> = Vec::new();
    for video in videos {
        if !ids.contains(&video.video_id.as_str()) {
            ids.push(&video.video_id);
        }
    }
    ids.len()
}

/// The scan's progress entry, as the reactive map holds it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnavailableScan {
    pub checked: usize,
    pub total: usize,
    pub uncertain: usize,
}

impl UnavailableScan {
    pub fn new(total: usize) -> Self {
        Self {
            checked: 0,
            total,
            uncertain: 0,
        }
    }

    /// `Object.assign(scan, progress)`: the reported counts replace the
    /// entry's, the total the scan started with stays unless reported.
    pub fn apply_progress(&mut self, checked: usize, total: usize, uncertain: usize) {
        self.checked = checked;
        self.total = total;
        self.uncertain = uncertain;
    }

    /// Bar percentage; an empty scan stays at 0 instead of dividing by 0.
    pub fn percentage(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.checked as f64 / self.total as f64 * 100.0
        }
    }
}

/// The local checker is used only where the Local API exists and the
/// backend preference is not Invidious (`usesInvidiousApi`, decided by
/// the caller).
pub fn scan_uses_local_api(supports_local_api: bool, uses_invidious_api: bool) -> bool {
    supports_local_api && !uses_invidious_api
}

/// How long one availability check in a scan may take.
pub const SCAN_CHECK_TIMEOUT_MS: u64 = 20_000;

/// Which toast a finished scan shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanToast {
    /// Nothing to remove and everything could be checked.
    NoneToRemove,
    /// Nothing to remove, but some videos could not be checked.
    NoneToRemoveWithUnchecked,
    /// Ask before removing the unavailable videos.
    ConfirmRemoval,
}

pub fn scan_toast(unavailable_count: usize, uncertain: usize) -> ScanToast {
    if unavailable_count > 0 {
        ScanToast::ConfirmRemoval
    } else if uncertain > 0 {
        ScanToast::NoneToRemoveWithUnchecked
    } else {
        ScanToast::NoneToRemove
    }
}

/// The removal a confirmed scan performs, or `None` when the playlist
/// is gone or nothing in it matches any more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistRemoval {
    /// Item IDs to remove, in playlist order.
    pub playlist_item_ids: Vec<String>,
    /// Video IDs to drop from history: the removed ones that no kept
    /// entry still lists, each once, in first-removed order.
    pub video_ids: Vec<String>,
    /// How many entries are removed.
    pub removed_count: usize,
}

pub fn playlist_removal(
    playlist_present: bool,
    videos: &[PlaylistTaskVideo],
    item_ids: &[&str],
) -> Option<PlaylistRemoval> {
    if !playlist_present {
        return None;
    }
    let removed: Vec<&PlaylistTaskVideo> = videos
        .iter()
        .filter(|video| item_ids.contains(&video.playlist_item_id.as_str()))
        .collect();
    if removed.is_empty() {
        return None;
    }
    let kept_video_ids: Vec<&str> = videos
        .iter()
        .filter(|video| !item_ids.contains(&video.playlist_item_id.as_str()))
        .map(|video| video.video_id.as_str())
        .collect();
    let mut video_ids: Vec<String> = Vec::new();
    for video in &removed {
        if !kept_video_ids.contains(&video.video_id.as_str())
            && !video_ids.contains(&video.video_id)
        {
            video_ids.push(video.video_id.clone());
        }
    }
    Some(PlaylistRemoval {
        playlist_item_ids: removed
            .iter()
            .map(|video| video.playlist_item_id.clone())
            .collect(),
        video_ids,
        removed_count: removed.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(video_id: &str, item_id: &str) -> PlaylistTaskVideo {
        PlaylistTaskVideo {
            video_id: video_id.to_string(),
            playlist_item_id: item_id.to_string(),
            external_media: false,
        }
    }

    #[test]
    fn load_progress_needs_a_total_and_caps_at_100() {
        assert_eq!(load_progress_percentage(1.0, 4.0), Some(25.0));
        assert_eq!(load_progress_percentage(5.0, 4.0), Some(100.0));
        assert_eq!(load_progress_percentage(0.0, 0.0), None);
        assert_eq!(load_progress_percentage(3.0, -1.0), None);
        assert!(load_failure_is_reported(false));
        assert!(!load_failure_is_reported(true));
    }

    #[test]
    fn adding_missing_needs_a_source_and_no_running_add() {
        assert!(can_add_missing_videos(true, Some("PL1"), false));
        assert!(!can_add_missing_videos(false, Some("PL1"), false));
        assert!(!can_add_missing_videos(true, None, false));
        assert!(!can_add_missing_videos(true, Some(""), false));
        assert!(!can_add_missing_videos(true, Some("PL1"), true));
    }

    #[test]
    fn reported_name_prefers_current_even_when_empty() {
        assert_eq!(reported_playlist_name(Some("New"), "Old"), "New");
        assert_eq!(reported_playlist_name(Some(""), "Old"), "");
        assert_eq!(reported_playlist_name(None, "Old"), "Old");
        assert_eq!(add_missing_toast(true), AddMissingToast::Updated);
        assert_eq!(add_missing_toast(false), AddMissingToast::UpdateFailed);
    }

    #[test]
    fn scan_skips_external_media_and_counts_distinct_ids() {
        let mut external = video("ext", "i3");
        external.external_media = true;
        let videos = vec![video("a", "i1"), video("a", "i2"), external];
        assert!(can_scan_playlist(true, false));
        assert!(!can_scan_playlist(true, true));
        assert!(!can_scan_playlist(false, false));
        let scanned = videos_to_scan(&videos);
        assert_eq!(scanned.len(), 2);
        assert_eq!(
            scan_total(&scanned.iter().map(|v| (*v).clone()).collect::<Vec<_>>()),
            1
        );
        assert_eq!(scan_total(&videos), 2);
        assert_eq!(scan_total(&[]), 0);
    }

    #[test]
    fn scan_progress_percentage_handles_empty_scans() {
        let mut scan = UnavailableScan::new(0);
        assert_eq!(scan.percentage(), 0.0);
        scan.apply_progress(0, 0, 0);
        assert_eq!(scan.percentage(), 0.0);
        let mut scan = UnavailableScan::new(4);
        scan.apply_progress(1, 4, 1);
        assert_eq!(
            scan,
            UnavailableScan {
                checked: 1,
                total: 4,
                uncertain: 1
            }
        );
        assert_eq!(scan.percentage(), 25.0);
        assert!(scan_uses_local_api(true, false));
        assert!(!scan_uses_local_api(true, true));
        assert!(!scan_uses_local_api(false, false));
    }

    #[test]
    fn scan_toast_depends_on_unavailable_and_uncertain() {
        assert_eq!(scan_toast(0, 0), ScanToast::NoneToRemove);
        assert_eq!(scan_toast(0, 2), ScanToast::NoneToRemoveWithUnchecked);
        assert_eq!(scan_toast(3, 0), ScanToast::ConfirmRemoval);
        assert_eq!(scan_toast(3, 2), ScanToast::ConfirmRemoval);
    }

    #[test]
    fn removal_keeps_video_ids_still_listed() {
        // "a" is removed once but kept once, so its ID stays in history;
        // "b" is removed twice and reported once.
        let videos = vec![
            video("a", "i1"),
            video("b", "i2"),
            video("a", "i3"),
            video("b", "i4"),
        ];
        let removal = playlist_removal(true, &videos, &["i1", "i2", "i4"]).unwrap();
        assert_eq!(removal.playlist_item_ids, ["i1", "i2", "i4"]);
        assert_eq!(removal.video_ids, ["b"]);
        assert_eq!(removal.removed_count, 3);
    }

    #[test]
    fn removal_is_none_without_playlist_or_matches() {
        let videos = vec![video("a", "i1")];
        assert_eq!(playlist_removal(false, &videos, &["i1"]), None);
        assert_eq!(playlist_removal(true, &videos, &["nope"]), None);
        assert_eq!(playlist_removal(true, &[], &["i1"]), None);
        assert_eq!(playlist_removal(true, &videos, &[]), None);
    }
}
