//! The legacy-format quality menu, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/LegacyQualitySelection.js`.
//!
//! The menu lists the legacy formats by descending resolution, marks the
//! active one, and on selection dispatches `setLegacyFormat` with the
//! playback position and the caption track to restore. The active
//! format is read live, so the button reflects it regardless of when
//! Shaka (re)creates the element relative to the event.
//!
//! There is no direct JavaScript unit test for this module, so the tests
//! below cover each branch of the source instead.
//!
//! Caller boundary: the caller owns the DOM, the Shaka settings menu,
//! and the player. Formats are opaque ids with their quality label; the
//! caller supplies each format's resolution (the
//! `getLegacyFormatResolution` decision lives in `legacy_format_quality`)
//! and performs the focus, caption hiding, and event dispatch this
//! module decides. The Shaka player itself stays in the documented JS
//! bridge; this is the quality-selection logic around it.

/// Class on the menu button, beside `shaka-tooltip-status`.
pub const LEGACY_QUALITY_BUTTON_CLASS: &str = "legacy-quality-button";
pub const TOOLTIP_STATUS_CLASS: &str = "shaka-tooltip-status";
/// Class on the menu element.
pub const LEGACY_QUALITIES_MENU_CLASS: &str = "legacy-qualities";
/// Class on each format button in the menu.
pub const LEGACY_RESOLUTION_CLASS: &str = "legacy-resolution";
/// Class marking the chosen item's span; the checkmark icon is appended
/// to its button.
pub const CHOSEN_ITEM_CLASS: &str = "shaka-chosen-item";
/// Class toggled on the button while a submenu is open, and on the menu
/// while it is hidden.
pub const HIDDEN_CLASS: &str = "shaka-hidden";
/// Role of each format button; `aria-checked` follows the selection.
pub const FORMAT_BUTTON_ROLE: &str = "menuitemradio";

/// Icons by their `PlayerIcons` names; the caller holds the path data.
pub const BUTTON_ICON_NAME: &str = "TUNE_FILLED";
pub const CHECKMARK_ICON_NAME: &str = "DONE_FILLED";
/// The checkmark is decorative: `aria-hidden` is always `"true"`.
pub const CHECKMARK_ARIA_HIDDEN: bool = true;

/// Localization key for the button, back button, and name span labels,
/// which are always populated, even before a format is active.
pub const RESOLUTION_LABEL_KEY: &str = "RESOLUTION";

/// Events the menu listens to on the player's event target.
pub const SET_LEGACY_FORMAT_EVENT: &str = "setLegacyFormat";
pub const LEGACY_FORMAT_METADATA_CHANGED_EVENT: &str = "legacyFormatMetadataChanged";
/// Player event after which the selection re-syncs, covering the
/// format-fallback case where the element is recreated first.
pub const PLAYER_LOADED_EVENT: &str = "loaded";

/// One legacy format as the menu needs it. Identity is the `id`: the
/// source compares format objects by reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyFormat {
    pub id: u64,
    pub quality_label: String,
    /// Resolution for ordering, as `getLegacyFormatResolution` reports
    /// it; `None` sorts as 0, as the source's `?? 0` does.
    pub resolution: Option<u32>,
}

/// The menu order: descending resolution, stable for equal resolutions
/// (the source's `toSorted` is stable too).
pub fn sorted_legacy_formats(formats: &[LegacyFormat]) -> Vec<LegacyFormat> {
    let mut sorted = formats.to_vec();
    sorted.sort_by_key(|format| std::cmp::Reverse(format.resolution.unwrap_or(0)));
    sorted
}

/// The span labels in menu order, for `legacyFormatMetadataChanged`:
/// button `index` shows `labels[index]`.
pub fn format_labels(sorted: &[LegacyFormat]) -> Vec<&str> {
    sorted
        .iter()
        .map(|format| format.quality_label.as_str())
        .collect()
}

/// Whether the menu button carries [`HIDDEN_CLASS`]: hidden while a
/// submenu is open (`checkAvailability`).
pub fn button_hidden(is_sub_menu_opened: bool) -> bool {
    is_sub_menu_opened
}

/// What the caller applies to the menu for the active format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacySelectionView {
    /// Index of the active format in the sorted list, when it is in the
    /// list. That button gets `aria-checked="true"`, the chosen-item
    /// class, and the checkmark; every other button is unchecked and
    /// the previous selection is cleared first.
    pub selected_index: Option<usize>,
    /// Status text for the button, derived from the active format
    /// directly so it stays correct even if the format is not in the
    /// rendered list. `None` when no format is active yet; the labels
    /// are still populated in that case.
    pub status_text: Option<String>,
    /// Move focus to the selected button. Only while the menu is
    /// actually visible, so programmatic updates do not steal focus
    /// into a hidden submenu.
    pub focus_selected: bool,
}

/// The selection view for `active` (read live by the caller), given
/// whether the menu carries [`HIDDEN_CLASS`] and whether the selected
/// button has an offset parent.
pub fn selection_view(
    sorted: &[LegacyFormat],
    active: Option<&LegacyFormat>,
    menu_hidden: bool,
    selected_button_has_offset_parent: bool,
) -> LegacySelectionView {
    let Some(active) = active else {
        return LegacySelectionView {
            selected_index: None,
            status_text: None,
            focus_selected: false,
        };
    };
    let selected_index = sorted.iter().position(|format| format.id == active.id);
    LegacySelectionView {
        selected_index,
        status_text: Some(active.quality_label.clone()),
        focus_selected: selected_index.is_some()
            && !menu_hidden
            && selected_button_has_offset_parent,
    }
}

/// What selecting a format does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LegacyFormatSelection {
    /// The selected format is already active; the source returns
    /// without dispatching anything.
    AlreadyActive,
    /// Dispatch `setLegacyFormat` with this detail. Captions are hidden
    /// before switching when a caption track is active, because Shaka
    /// and the browser do not clean up displayed captions when
    /// switching away from the legacy formats.
    Switch {
        format_id: u64,
        playback_position: f64,
        restore_caption_index: Option<usize>,
        hide_captions_first: bool,
        user_selected: bool,
    },
}

/// Decides a format selection, given the active format's id, the
/// player's current time, and which caption tracks are active.
pub fn select_format(
    selected_id: u64,
    active_id: Option<u64>,
    playback_position: f64,
    caption_tracks_active: &[bool],
) -> LegacyFormatSelection {
    if active_id == Some(selected_id) {
        return LegacyFormatSelection::AlreadyActive;
    }
    let restore_caption_index = caption_tracks_active.iter().position(|active| *active);
    LegacyFormatSelection::Switch {
        format_id: selected_id,
        playback_position,
        restore_caption_index,
        hide_captions_first: restore_caption_index.is_some(),
        user_selected: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(id: u64, label: &str, resolution: Option<u32>) -> LegacyFormat {
        LegacyFormat {
            id,
            quality_label: label.to_string(),
            resolution,
        }
    }

    #[test]
    fn sorts_by_descending_resolution_stably_with_none_as_zero() {
        let formats = [
            format(1, "360p", Some(360)),
            format(2, "1080p", Some(1080)),
            format(3, "720p", Some(720)),
            format(4, "unknown", None),
            format(5, "720p60", Some(720)),
        ];
        let sorted = sorted_legacy_formats(&formats);
        let ids: Vec<u64> = sorted.iter().map(|format| format.id).collect();
        // Equal resolutions keep their source order; None sorts last.
        assert_eq!(ids, [2, 3, 5, 1, 4]);
        assert_eq!(
            format_labels(&sorted),
            ["1080p", "720p", "720p60", "360p", "unknown"]
        );
    }

    #[test]
    fn button_hides_while_submenu_open() {
        assert!(button_hidden(true));
        assert!(!button_hidden(false));
    }

    #[test]
    fn no_active_format_means_no_selection_or_status() {
        let sorted = [format(1, "720p", Some(720))];
        let view = selection_view(&sorted, None, false, true);
        assert_eq!(
            view,
            LegacySelectionView {
                selected_index: None,
                status_text: None,
                focus_selected: false,
            }
        );
    }

    #[test]
    fn active_format_in_list_is_selected_and_focused_when_visible() {
        let sorted = [format(1, "1080p", Some(1080)), format(2, "720p", Some(720))];
        let view = selection_view(&sorted, Some(&sorted[1]), false, true);
        assert_eq!(view.selected_index, Some(1));
        assert_eq!(view.status_text.as_deref(), Some("720p"));
        assert!(view.focus_selected);

        // A hidden menu or a button without an offset parent must not
        // steal focus.
        assert!(!selection_view(&sorted, Some(&sorted[1]), true, true).focus_selected);
        assert!(!selection_view(&sorted, Some(&sorted[1]), false, false).focus_selected);
    }

    #[test]
    fn active_format_outside_list_still_sets_status_text() {
        let sorted = [format(1, "1080p", Some(1080))];
        let active = format(9, "480p", Some(480));
        let view = selection_view(&sorted, Some(&active), false, true);
        assert_eq!(view.selected_index, None);
        assert_eq!(view.status_text.as_deref(), Some("480p"));
        assert!(!view.focus_selected);
    }

    #[test]
    fn selecting_the_active_format_does_nothing() {
        assert_eq!(
            select_format(2, Some(2), 12.5, &[true]),
            LegacyFormatSelection::AlreadyActive
        );
    }

    #[test]
    fn selecting_another_format_restores_active_caption() {
        assert_eq!(
            select_format(2, Some(1), 12.5, &[false, true, true]),
            LegacyFormatSelection::Switch {
                format_id: 2,
                playback_position: 12.5,
                restore_caption_index: Some(1),
                hide_captions_first: true,
                user_selected: true,
            }
        );
        // No active caption track: nothing to hide or restore.
        assert_eq!(
            select_format(2, None, 0.0, &[false, false]),
            LegacyFormatSelection::Switch {
                format_id: 2,
                playback_position: 0.0,
                restore_caption_index: None,
                hide_captions_first: false,
                user_selected: true,
            }
        );
        assert_eq!(
            select_format(2, None, 0.0, &[]),
            LegacyFormatSelection::Switch {
                format_id: 2,
                playback_position: 0.0,
                restore_caption_index: None,
                hide_captions_first: false,
                user_selected: true,
            }
        );
    }
}
