//! Pure decisions of `useSecondaryCaptions`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/useSecondaryCaptions.js`),
//! the second caption track shown alongside Shaka's single track.
//!
//! Caller boundary: Vue refs and watchers, the store, fetching and
//! parsing caption files with Shaka, abort controllers, and the
//! `ResizeObserver` stay with the caller. There is no JavaScript unit
//! test for this composable, so the tests below follow its rules.
//! Preserved quirks: a pending locale pick is shared module state so a
//! replacement player reads it back, and only the latest pick may clear
//! it; the caption box padding is 5% of height and width in pixels
//! because a percentage padding cannot express Shaka's region.

/// Share of the caption area used as padding on each axis.
pub const BOX_PADDING_SHARE: f64 = 0.05;

/// Geometry of the secondary captions box, following Shaka's caption
/// area (`inset`, `inlineSize`, `blockSize`, `padding` in the source).
#[derive(Clone, Debug, PartialEq)]
pub struct CaptionsBox {
    pub inset: String,
    pub inline_size: String,
    pub block_size: String,
    pub padding: String,
}

/// The box for a text container, or `None` when it has no size yet.
pub fn captions_box(
    offset_top: f64,
    offset_left: f64,
    offset_width: f64,
    offset_height: f64,
) -> Option<CaptionsBox> {
    if offset_width == 0.0 || offset_height == 0.0 {
        return None;
    }
    Some(CaptionsBox {
        inset: format!("{offset_top}px auto auto {offset_left}px"),
        inline_size: format!("{offset_width}px"),
        block_size: format!("{offset_height}px"),
        padding: format!(
            "{}px {}px",
            offset_height * BOX_PADDING_SHARE,
            offset_width * BOX_PADDING_SHARE
        ),
    })
}

/// Whether a caption is the one already shown as the main track: same
/// language and same label as the active track.
pub fn is_shown_as_main_caption(
    caption_language: &str,
    caption_label: &str,
    active: Option<(&str, &str)>,
) -> bool {
    active.is_some_and(|(language, label)| language == caption_language && label == caption_label)
}

/// The remembered locale: the pending pick while its settings write is
/// in flight, otherwise the stored setting.
pub fn remembered_locale<'a>(pending: Option<&'a str>, stored: &'a str) -> &'a str {
    pending.unwrap_or(stored)
}

/// Whether selecting a caption writes the remembered locale: only when
/// remembering and the language actually changed.
pub fn should_write_locale(remember: bool, language: &str, remembered: &str) -> bool {
    remember && language != remembered
}

/// Shared pending-locale state: picks are counted so an earlier write
/// that settles late cannot clear a later pick, even of the same
/// language.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PendingLocale {
    pub pending: Option<String>,
    pub picks: u64,
}

impl PendingLocale {
    /// Records a pick and returns its sequence number.
    pub fn pick(&mut self, language: &str) -> u64 {
        self.picks += 1;
        self.pending = Some(language.to_owned());
        self.picks
    }

    /// Clears the pending locale when the settling write is the latest
    /// pick.
    pub fn settle(&mut self, pick: u64) {
        if self.picks == pick {
            self.pending = None;
        }
    }
}

/// Whether the remembered secondary captions should load now: a
/// language is remembered, main captions are shown, the stream is not
/// live, and the current secondary caption is not already in the list.
pub fn should_restore(
    language: &str,
    has_active_track: bool,
    is_live: bool,
    current_still_listed: bool,
) -> bool {
    !language.is_empty() && has_active_track && !is_live && !current_still_listed
}

/// Whether secondary text may show: only together with the main
/// captions, and not when it duplicates the main track. Turning
/// captions off hides both.
pub fn text_visible(has_active_track: bool, shown_as_main: bool) -> bool {
    has_active_track && !shown_as_main
}

/// The cue lookup time: playback time minus the caption timing offset.
pub fn cue_time(current_time: f64, timing_offset: f64) -> f64 {
    current_time - timing_offset
}

/// Whether a failed load is logged: aborted loads and declined
/// translation downloads stay silent.
pub fn should_log_load_error(aborted: bool, download_not_confirmed: bool) -> bool {
    !aborted && !download_not_confirmed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_follows_the_text_container_with_five_percent_padding() {
        let captions = captions_box(10.0, 20.0, 400.0, 100.0).unwrap();
        assert_eq!(captions.inset, "10px auto auto 20px");
        assert_eq!(captions.inline_size, "400px");
        assert_eq!(captions.block_size, "100px");
        assert_eq!(captions.padding, "5px 20px");
        assert_eq!(captions_box(0.0, 0.0, 0.0, 100.0), None);
        assert_eq!(captions_box(0.0, 0.0, 400.0, 0.0), None);
    }

    #[test]
    fn main_caption_match_needs_language_and_label() {
        assert!(is_shown_as_main_caption(
            "en",
            "English",
            Some(("en", "English"))
        ));
        assert!(!is_shown_as_main_caption(
            "en",
            "English (auto)",
            Some(("en", "English"))
        ));
        assert!(!is_shown_as_main_caption("en", "English", None));
    }

    #[test]
    fn pending_pick_wins_and_only_the_latest_settle_clears_it() {
        let mut pending = PendingLocale::default();
        let first = pending.pick("de");
        let second = pending.pick("de");
        assert_eq!(remembered_locale(pending.pending.as_deref(), "en"), "de");
        pending.settle(first);
        assert_eq!(pending.pending.as_deref(), Some("de"));
        pending.settle(second);
        assert_eq!(pending.pending, None);
        assert_eq!(remembered_locale(None, "en"), "en");
    }

    #[test]
    fn locale_writes_only_for_a_remembered_change() {
        assert!(should_write_locale(true, "de", "en"));
        assert!(!should_write_locale(true, "en", "en"));
        assert!(!should_write_locale(false, "de", "en"));
    }

    #[test]
    fn restore_needs_language_main_track_and_not_live() {
        assert!(should_restore("de", true, false, false));
        assert!(!should_restore("", true, false, false));
        assert!(!should_restore("de", false, false, false));
        assert!(!should_restore("de", true, true, false));
        assert!(!should_restore("de", true, false, true));
    }

    #[test]
    fn text_hides_with_main_captions_and_offsets_apply() {
        assert!(text_visible(true, false));
        assert!(!text_visible(false, false));
        assert!(!text_visible(true, true));
        assert_eq!(cue_time(12.5, 0.5), 12.0);
        assert!(should_log_load_error(false, false));
        assert!(!should_log_load_error(true, false));
        assert!(!should_log_load_error(false, true));
    }
}
