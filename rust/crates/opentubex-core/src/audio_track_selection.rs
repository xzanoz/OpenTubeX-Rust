//! Port of the pure menu decisions in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/AudioTrackSelection.js`.
//!
//! The caller owns Shaka (the player, track deduplication, selection and
//! configuration), the DOM, `Intl.DisplayNames`, and localization. It
//! passes the deduplicated tracks plus their serialized form (the
//! source's `JSON.stringify(tracks)` fingerprint) and each track's
//! language display name, and applies the render plan returned here.
//! There is no JS unit test for this component's logic (only a source
//! scan in `tests/unit/intl-formatter-caches.test.mjs`); the tests below
//! follow the source branches.

pub const BUTTON_CLASS: &str = "audio-track-button";
pub const BUTTON_TOOLTIP_CLASS: &str = "shaka-tooltip-status";
pub const MENU_CLASS: &str = "audio-tracks";
pub const CHOSEN_ITEM_CLASS: &str = "shaka-chosen-item";
pub const BACK_BUTTON_SELECTOR: &str = ".shaka-back-to-overflow-button";
/// Player events that refresh the menu.
pub const REFRESH_EVENTS: [&str; 4] = ["loading", "trackschanged", "variantchanged", "adaptation"];
pub const NAME_KEY: &str = "Video.Player.Audio Tracks";
pub const BACK_KEY: &str = "BACK";
/// Language tag meaning "undefined": never stored as a preference.
pub const UNDEFINED_LANGUAGE: &str = "und";

/// One deduplicated audio track, as much of it as the menu reads.
/// `language_display_name` is the caller's `Intl.DisplayNames` result
/// for `language`, used only when there is no label.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioTrack {
    pub label: Option<String>,
    pub language: String,
    pub language_display_name: String,
    pub active: bool,
    pub spatial_audio: Option<bool>,
    pub channels_count: Option<u32>,
}

/// One menu row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackRow {
    pub text: String,
    /// `aria-checked` on the `menuitemradio` button.
    pub aria_checked: &'static str,
    /// Whether the checkmark and chosen styling attach to this row.
    pub chosen: bool,
}

/// A menu rebuild: rows in track order, the current-selection text
/// (the last active track's text, or the previous text when none is
/// active), the `shaka-status` attribute (the same text), and the
/// track count that drives visibility.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderPlan {
    pub rows: Vec<TrackRow>,
    pub current_selection: String,
    pub count: usize,
}

/// The menu's remembered state: the last rendered fingerprint, the
/// current-selection text, and the rendered track count.
#[derive(Clone, Debug, Default)]
pub struct AudioTrackMenu {
    rendered_tracks: Option<String>,
    current_selection: String,
    audio_track_count: usize,
}

impl AudioTrackMenu {
    pub fn new() -> Self {
        Self::default()
    }

    /// Rebuilds the menu unless the serialized tracks are unchanged:
    /// adaptation and variant changes fire throughout playback, and
    /// rebuilding an unchanged list would cancel a scrollbar drag and
    /// reset the menu. Returns `None` when nothing changed.
    pub fn update(&mut self, tracks: &[AudioTrack], serialized_tracks: &str) -> Option<RenderPlan> {
        if self.rendered_tracks.as_deref() == Some(serialized_tracks) {
            return None;
        }
        self.rendered_tracks = Some(serialized_tracks.to_string());
        let mut rows = Vec::with_capacity(tracks.len());
        for track in tracks {
            let text = match track.label.as_deref().filter(|label| !label.is_empty()) {
                Some(label) => label.to_string(),
                None => track.language_display_name.clone(),
            };
            if track.active {
                self.current_selection = text.clone();
            }
            rows.push(TrackRow {
                text,
                aria_checked: if track.active { "true" } else { "false" },
                chosen: track.active,
            });
        }
        self.audio_track_count = rows.len();
        Some(RenderPlan {
            count: rows.len(),
            current_selection: self.current_selection.clone(),
            rows,
        })
    }

    /// The button hides (`shaka-hidden`) with at most one track, or
    /// while a submenu is open.
    pub fn hidden(&self, is_sub_menu_opened: bool) -> bool {
        self.audio_track_count <= 1 || is_sub_menu_opened
    }
}

/// What selecting a track does: its `codecs` are cleared before the
/// caller hands it to the player, and the player configuration gains a
/// spatial-audio preference always, a language preference unless the
/// language is `und`, a label preference when labelled, and a channel
/// preference when the count is present and non-zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionPlan {
    pub clear_codecs: bool,
    pub prefer_spatial_audio: Option<bool>,
    pub preferred_audio_language: Option<String>,
    pub preferred_audio_label: Option<String>,
    pub preferred_audio_channel_count: Option<u32>,
}

pub fn selection_plan(track: &AudioTrack) -> SelectionPlan {
    SelectionPlan {
        clear_codecs: true,
        prefer_spatial_audio: track.spatial_audio,
        preferred_audio_language: (track.language != UNDEFINED_LANGUAGE)
            .then(|| track.language.clone()),
        preferred_audio_label: track.label.clone().filter(|label| !label.is_empty()),
        preferred_audio_channel_count: track.channels_count.filter(|count| *count != 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(label: Option<&str>, language: &str, display: &str, active: bool) -> AudioTrack {
        AudioTrack {
            label: label.map(str::to_string),
            language: language.to_string(),
            language_display_name: display.to_string(),
            active,
            spatial_audio: None,
            channels_count: None,
        }
    }

    #[test]
    fn rows_use_label_then_display_name_and_mark_active() {
        let mut menu = AudioTrackMenu::new();
        let tracks = vec![
            track(Some("English (US)"), "en", "English", false),
            track(None, "ja", "Japanese", true),
            track(Some(""), "und", "Undetermined", false),
        ];
        let plan = menu.update(&tracks, "v1").unwrap();
        assert_eq!(plan.count, 3);
        assert_eq!(plan.current_selection, "Japanese");
        assert_eq!(plan.rows[0].text, "English (US)");
        assert_eq!(plan.rows[0].aria_checked, "false");
        assert!(!plan.rows[0].chosen);
        assert_eq!(plan.rows[1].aria_checked, "true");
        assert!(plan.rows[1].chosen);
        assert_eq!(plan.rows[2].text, "Undetermined");
        assert!(!menu.hidden(false));
        assert!(menu.hidden(true));
    }

    #[test]
    fn unchanged_tracks_do_not_rebuild_and_selection_text_persists() {
        let mut menu = AudioTrackMenu::new();
        let tracks = vec![track(None, "en", "English", true)];
        assert!(menu.update(&tracks, "same").is_some());
        assert!(menu.hidden(false)); // one track
        assert_eq!(menu.update(&tracks, "same"), None);
        // A rebuild with no active track keeps the previous selection text.
        let inactive = vec![
            track(None, "en", "English", false),
            track(None, "ja", "Japanese", false),
        ];
        let plan = menu.update(&inactive, "changed").unwrap();
        assert_eq!(plan.current_selection, "English");
        assert_eq!(plan.count, 2);
    }

    #[test]
    fn last_active_track_wins_the_current_selection() {
        let mut menu = AudioTrackMenu::new();
        let tracks = vec![
            track(None, "en", "English", true),
            track(None, "ja", "Japanese", true),
        ];
        assert_eq!(
            menu.update(&tracks, "v").unwrap().current_selection,
            "Japanese"
        );
    }

    #[test]
    fn selection_plan_preferences_follow_the_source() {
        let mut full = track(Some("English (US)"), "en", "English", true);
        full.spatial_audio = Some(true);
        full.channels_count = Some(6);
        assert_eq!(
            selection_plan(&full),
            SelectionPlan {
                clear_codecs: true,
                prefer_spatial_audio: Some(true),
                preferred_audio_language: Some("en".to_string()),
                preferred_audio_label: Some("English (US)".to_string()),
                preferred_audio_channel_count: Some(6),
            }
        );
        let mut bare = track(None, "und", "Undetermined", false);
        bare.channels_count = Some(0);
        assert_eq!(
            selection_plan(&bare),
            SelectionPlan {
                clear_codecs: true,
                prefer_spatial_audio: None,
                preferred_audio_language: None,
                preferred_audio_label: None,
                preferred_audio_channel_count: None,
            }
        );
    }
}
