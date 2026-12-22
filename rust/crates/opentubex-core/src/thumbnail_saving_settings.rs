//! Port of the pure decisions in
//! `src/renderer/components/Settings/Downloads/ThumbnailSavingSettings.vue`:
//! the thumbnail saving settings section, its filename pattern preview,
//! and its field grid.
//!
//! Caller boundary: Vue rendering, the store, choosing a folder,
//! `displayAndroidPath`, parsing the pattern (`parseThumbnailFileName`,
//! whose result or error message the caller supplies), toasts, and the
//! platform capability flags stay with the caller. There is no
//! JavaScript unit test for this component, so the tests below follow
//! its rules. Preserved quirks: an empty pattern previews and saves as
//! the default pattern, an invalid pattern is never dispatched, and
//! the automatic manager shows whenever a folder is supported, even
//! before downloads are enabled, because it embeds the download
//! settings then.

/// Default filename pattern, also the input placeholder.
pub const DEFAULT_PATTERN: &str = "%c - %v [%i]";
/// Example video id used for the filename preview.
pub const EXAMPLE_VIDEO_ID: &str = "dQw4w9WgXcQ";
/// Store dispatch for the enable toggle.
pub const ENABLE_DISPATCH: &str = "updateEnableThumbnailSaving";
/// Store dispatch clearing or setting the folder path.
pub const FOLDER_DISPATCH: &str = "updateThumbnailFolderPath";
/// Store dispatch for a valid filename pattern.
pub const PATTERN_DISPATCH: &str = "updateThumbnailFilenamePattern";

/// Whether the fields under the toggle show: only while saving is on.
pub fn shows_fields(enabled: bool) -> bool {
    enabled
}

/// Whether the ask-where-to-save hint shows instead of a folder field:
/// enabled, but this platform has no thumbnail folder.
pub fn shows_ask_hint(enabled: bool, supports_folder: bool) -> bool {
    enabled && !supports_folder
}

/// Whether the folder picker shows.
pub fn shows_folder_picker(enabled: bool, supports_folder: bool) -> bool {
    enabled && supports_folder
}

/// Whether media downloads are enabled: yt-dlp support and the setting.
pub fn media_downloads_enabled(supports_yt_dlp: bool, downloads_setting: bool) -> bool {
    supports_yt_dlp && downloads_setting
}

/// Whether the automatic saving manager shows: automatic rules need a
/// folder to save into without asking, so folder support alone decides.
pub fn shows_automatic_manager(enabled: bool, supports_folder: bool) -> bool {
    enabled && supports_folder
}

/// Whether the embedded automatic download settings show inside the
/// manager: only while media downloads are not yet enabled.
pub fn shows_embedded_download_settings(media_downloads_enabled: bool) -> bool {
    !media_downloads_enabled
}

/// The pattern actually previewed and saved: the trimmed input, or the
/// default when it is empty.
pub fn effective_pattern(input: &str) -> &str {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        DEFAULT_PATTERN
    } else {
        trimmed
    }
}

/// The preview text for a pattern the caller parsed: the file name with
/// its `.jpg` extension, or the warning marker and error message.
pub fn filename_example(parsed: Result<&str, &str>) -> String {
    match parsed {
        Ok(file_name) => format!("{file_name}.jpg"),
        Err(message) => format!("\u{2757} {message}"),
    }
}

/// The pattern to dispatch for an input, or `None` when the caller's
/// parse of it failed: invalid patterns update the preview only.
pub fn pattern_to_dispatch(input: &str, valid: bool) -> Option<&str> {
    valid.then_some(effective_pattern(input))
}

/// Field grid columns: two, collapsing to one at a settings content
/// inline size of 860px or less.
pub fn grid_columns(container_inline_px: f64) -> u32 {
    if container_inline_px <= 860.0 {
        1
    } else {
        2
    }
}

/// One grid column's inline size: capped at 410px wide, or at
/// `340px + 2 * 84px` in the single-column layout, never below zero.
pub fn column_inline_px(container_inline_px: f64) -> f64 {
    if grid_columns(container_inline_px) == 1 {
        container_inline_px.clamp(0.0, 340.0 + 2.0 * 84.0)
    } else {
        ((container_inline_px - 12.0) / 2.0).clamp(0.0, 410.0)
    }
}

/// A field's inline size: 340px, less the input indicator space when
/// the container is narrower than that.
pub fn field_inline_px(container_inline_px: f64, indicator_space_px: f64) -> f64 {
    340.0_f64.min(container_inline_px - indicator_space_px)
}

/// The preview field's inline size: it spans both columns up to 70px
/// short of the grid end, or a plain 340px in the single-column layout.
pub fn preview_inline_px(grid_inline_px: f64) -> f64 {
    if grid_columns(grid_inline_px) == 1 {
        340.0
    } else {
        grid_inline_px - 70.0
    }
}

/// The automatic hint's maximum inline size.
pub const AUTOMATIC_HINT_MAX_INLINE_PX: f64 = 640.0;
/// Grid gaps: 16px between rows, 12px between columns.
pub const GRID_ROW_GAP_PX: f64 = 16.0;
pub const GRID_COLUMN_GAP_PX: f64 = 12.0;
/// Gap inside the automatic manager.
pub const AUTOMATIC_GAP_PX: f64 = 10.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_and_hint_follow_enable_and_folder_support() {
        assert!(shows_fields(true));
        assert!(!shows_fields(false));
        assert!(shows_ask_hint(true, false));
        assert!(!shows_ask_hint(true, true));
        assert!(!shows_ask_hint(false, false));
        assert!(shows_folder_picker(true, true));
        assert!(!shows_folder_picker(true, false));
    }

    #[test]
    fn automatic_manager_needs_only_a_folder() {
        assert!(media_downloads_enabled(true, true));
        assert!(!media_downloads_enabled(false, true));
        assert!(!media_downloads_enabled(true, false));
        assert!(shows_automatic_manager(true, true));
        assert!(!shows_automatic_manager(true, false));
        assert!(shows_embedded_download_settings(false));
        assert!(!shows_embedded_download_settings(true));
    }

    #[test]
    fn empty_pattern_falls_back_to_the_default() {
        assert_eq!(effective_pattern(""), DEFAULT_PATTERN);
        assert_eq!(effective_pattern("  "), DEFAULT_PATTERN);
        assert_eq!(effective_pattern(" %t "), "%t");
    }

    #[test]
    fn preview_shows_jpg_or_the_error() {
        assert_eq!(filename_example(Ok("Chan - Title")), "Chan - Title.jpg");
        assert_eq!(filename_example(Err("bad %x")), "\u{2757} bad %x");
    }

    #[test]
    fn only_valid_patterns_dispatch() {
        assert_eq!(pattern_to_dispatch(" %t ", true), Some("%t"));
        assert_eq!(pattern_to_dispatch("", true), Some(DEFAULT_PATTERN));
        assert_eq!(pattern_to_dispatch("%x", false), None);
    }

    #[test]
    fn grid_collapses_at_860() {
        assert_eq!(grid_columns(861.0), 2);
        assert_eq!(grid_columns(860.0), 1);
        assert_eq!(column_inline_px(1000.0), 410.0);
        assert_eq!(column_inline_px(700.0), 508.0);
        assert_eq!(column_inline_px(400.0), 400.0);
        assert_eq!(field_inline_px(500.0, 24.0), 340.0);
        assert_eq!(field_inline_px(300.0, 24.0), 276.0);
        assert_eq!(preview_inline_px(832.0), 340.0);
        assert_eq!(preview_inline_px(902.0), 832.0);
    }
}
