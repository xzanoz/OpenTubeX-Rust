//! Port of `src/renderer/store/modules/downloads.js`.
//!
//! Caller boundary: the store framework (Vuex today, Pinia later),
//! Vue's `toRaw`, and the download records themselves stay with the
//! caller, as does computing which downloads play locally
//! (`localPlaybackDownloadIds`, in the `download_playback` port).
//! The caller resolves `isDownloadPlaybackSupported` (also in that
//! port) into `playback_supported`, and rebuilds the local playback
//! index only when `local_playback_revision` changes: progress
//! updates arrive several times per second and replace downloads
//! without changing which files play locally. This module keeps the
//! playback signature of each stored download, the revision, and
//! the loaded flags. No JavaScript unit test covers this file, so
//! the tests below follow the branches of the source.

use std::collections::BTreeMap;

/// The fields of one downloaded file that decide which download
/// plays a video locally, in the source signature's order. `None`
/// is a missing field, which `JSON.stringify` writes as `null`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadPlaybackFile {
    pub video_id: Option<String>,
    pub extension: Option<String>,
    pub path: Option<String>,
    pub available: Option<bool>,
}

/// The fields of a download this module reads. `id` is the store
/// key; `files` is `None` where the record has no file list yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadRecord {
    pub id: String,
    pub mode: Option<String>,
    pub playback_supported: bool,
    pub files: Option<Vec<DownloadPlaybackFile>>,
}

/// A download's playback signature: its mode and its files'
/// playback fields. Compared structurally here where the source
/// compares the `JSON.stringify` of the same values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaybackSignature {
    pub mode: Option<String>,
    pub files: Vec<DownloadPlaybackFile>,
}

/// The signature of a download, or `None` for the source's empty
/// string: no download, or one whose playback is not supported.
pub fn playback_signature(download: Option<&DownloadRecord>) -> Option<PlaybackSignature> {
    let download = download.filter(|download| download.playback_supported)?;
    Some(PlaybackSignature {
        mode: download.mode.clone(),
        files: download.files.clone().unwrap_or_default(),
    })
}

/// The downloads module's state, minus the records themselves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DownloadsState {
    signatures: BTreeMap<String, Option<PlaybackSignature>>,
    /// Bumped whenever a download's playable files change, so the
    /// local playback index rebuilds only then.
    pub local_playback_revision: u64,
    pub yt_dlp_downloads_loaded: bool,
    /// Whether reading the download records failed, so they stay
    /// unknown in this window.
    pub yt_dlp_downloads_load_failed: bool,
}

impl DownloadsState {
    pub fn new() -> Self {
        Self::default()
    }

    /// How many downloads are stored.
    pub fn len(&self) -> usize {
        self.signatures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.signatures.is_empty()
    }

    /// Whether a download with this ID is stored.
    pub fn contains(&self, id: &str) -> bool {
        self.signatures.contains_key(id)
    }

    /// The stored signature of a download, if it is stored at all.
    pub fn signature_of(&self, id: &str) -> Option<&Option<PlaybackSignature>> {
        self.signatures.get(id)
    }

    /// `upsertYtDlpDownload`: store the download, bumping the
    /// revision when its playback signature changed. Returns
    /// whether the revision bumped.
    pub fn upsert_yt_dlp_download(&mut self, download: &DownloadRecord) -> bool {
        let signature = playback_signature(Some(download));
        let previous = self.signatures.get(&download.id).cloned().unwrap_or(None);
        let bumped = previous != signature;
        if bumped {
            self.local_playback_revision += 1;
        }
        self.signatures.insert(download.id.clone(), signature);
        bumped
    }

    /// `removeYtDlpDownload`: drop the download, bumping the
    /// revision only when it had a playback signature. Removing a
    /// download that is not stored changes nothing. Returns whether
    /// the revision bumped.
    pub fn remove_yt_dlp_download(&mut self, id: &str) -> bool {
        let bumped = matches!(self.signatures.remove(id), Some(Some(_)));
        if bumped {
            self.local_playback_revision += 1;
        }
        bumped
    }

    /// `setYtDlpDownloadsLoaded`.
    pub fn set_yt_dlp_downloads_loaded(&mut self) {
        self.yt_dlp_downloads_loaded = true;
    }

    /// `setYtDlpDownloadsLoadFailed`.
    pub fn set_yt_dlp_downloads_load_failed(&mut self) {
        self.yt_dlp_downloads_load_failed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(available: Option<bool>) -> DownloadPlaybackFile {
        DownloadPlaybackFile {
            video_id: Some("video".to_string()),
            extension: Some("mp4".to_string()),
            path: Some("/downloads/video.mp4".to_string()),
            available,
        }
    }

    fn download(
        id: &str,
        supported: bool,
        files: Option<Vec<DownloadPlaybackFile>>,
    ) -> DownloadRecord {
        DownloadRecord {
            id: id.to_string(),
            mode: Some("video".to_string()),
            playback_supported: supported,
            files,
        }
    }

    #[test]
    fn unsupported_and_missing_downloads_have_no_signature() {
        assert_eq!(playback_signature(None), None);
        assert_eq!(
            playback_signature(Some(&download("a", false, Some(vec![file(Some(true))])))),
            None
        );
        // A missing file list signs the same as an empty one.
        assert_eq!(
            playback_signature(Some(&download("a", true, None))),
            playback_signature(Some(&download("a", true, Some(vec![]))))
        );
    }

    #[test]
    fn progress_only_upserts_do_not_bump_the_revision() {
        let mut state = DownloadsState::new();
        let record = download("a", true, Some(vec![file(Some(true))]));
        assert!(state.upsert_yt_dlp_download(&record));
        assert_eq!(state.local_playback_revision, 1);
        // The same playable files again, as a progress update sends.
        assert!(!state.upsert_yt_dlp_download(&record));
        assert_eq!(state.local_playback_revision, 1);
        assert_eq!(state.len(), 1);
        assert!(state.contains("a"));
    }

    #[test]
    fn playable_file_changes_bump_the_revision() {
        let mut state = DownloadsState::new();
        assert!(state.upsert_yt_dlp_download(&download("a", true, Some(vec![file(Some(true))]))));
        // The file becoming unavailable changes which download plays.
        assert!(state.upsert_yt_dlp_download(&download("a", true, Some(vec![file(Some(false))]))));
        // So does a mode change.
        let mut audio = download("a", true, Some(vec![file(Some(false))]));
        audio.mode = Some("audio".to_string());
        assert!(state.upsert_yt_dlp_download(&audio));
        assert_eq!(state.local_playback_revision, 3);
    }

    #[test]
    fn unsupported_downloads_never_bump_on_upsert() {
        let mut state = DownloadsState::new();
        assert!(!state.upsert_yt_dlp_download(&download("a", false, Some(vec![file(Some(true))]))));
        assert!(!state.upsert_yt_dlp_download(&download("a", false, None)));
        assert_eq!(state.local_playback_revision, 0);
        // Becoming supported does bump.
        assert!(state.upsert_yt_dlp_download(&download("a", true, None)));
        assert_eq!(state.local_playback_revision, 1);
    }

    #[test]
    fn removal_bumps_only_for_signed_downloads() {
        let mut state = DownloadsState::new();
        state.upsert_yt_dlp_download(&download("signed", true, None));
        state.upsert_yt_dlp_download(&download("unsigned", false, None));
        let revision = state.local_playback_revision;
        assert!(!state.remove_yt_dlp_download("missing"));
        assert!(!state.remove_yt_dlp_download("unsigned"));
        assert_eq!(state.local_playback_revision, revision);
        assert!(state.remove_yt_dlp_download("signed"));
        assert_eq!(state.local_playback_revision, revision + 1);
        assert!(state.is_empty());
    }

    #[test]
    fn loaded_and_failed_flags_are_independent() {
        let mut state = DownloadsState::new();
        assert!(!state.yt_dlp_downloads_loaded);
        assert!(!state.yt_dlp_downloads_load_failed);
        state.set_yt_dlp_downloads_load_failed();
        assert!(state.yt_dlp_downloads_load_failed);
        assert!(!state.yt_dlp_downloads_loaded);
        state.set_yt_dlp_downloads_loaded();
        assert!(state.yt_dlp_downloads_loaded);
        assert!(state.yt_dlp_downloads_load_failed);
    }
}
