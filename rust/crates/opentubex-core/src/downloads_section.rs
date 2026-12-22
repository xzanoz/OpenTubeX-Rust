//! Port of the pure decisions in
//! `src/renderer/components/Settings/Downloads/DownloadsSection.vue`.
//! There is no JavaScript unit test for this component, so the tests
//! below follow the branches of the source instead.
//!
//! Caller boundary: Vue rendering and `supportsYtDlp` stay with the
//! caller, which passes its verdict in.

/// Class on the section's wrapper.
pub const WRAPPER_CLASS: &str = "settingsCategory";

/// One settings block of the downloads section, in render order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadSettingsBlock {
    Download,
    ThumbnailSaving,
}

/// The settings blocks shown, in order. Download settings need
/// yt-dlp support; thumbnail saving always shows.
pub fn downloads_sections(supports_yt_dlp: bool) -> Vec<DownloadSettingsBlock> {
    let mut sections = Vec::new();
    if supports_yt_dlp {
        sections.push(DownloadSettingsBlock::Download);
    }
    sections.push(DownloadSettingsBlock::ThumbnailSaving);
    sections
}

#[cfg(test)]
mod tests {
    use super::*;
    use DownloadSettingsBlock::*;

    #[test]
    fn yt_dlp_support_adds_download_settings_first() {
        assert_eq!(downloads_sections(true), [Download, ThumbnailSaving]);
    }

    #[test]
    fn without_yt_dlp_only_thumbnail_saving_shows() {
        assert_eq!(downloads_sections(false), [ThumbnailSaving]);
    }
}
