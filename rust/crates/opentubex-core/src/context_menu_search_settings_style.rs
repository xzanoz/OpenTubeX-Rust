//! The stylesheet geometry of `ContextMenuSearchSettings.css`
//! (`src/renderer/components/Settings/General/ContextMenuSearchSettings.css`),
//! the context-menu search engine list in general settings.
//!
//! Caller boundary: Vue rendering, the engine data, editing and
//! toggling state, subgrid support detection, and the theme custom
//! properties (`--primary-color`, `--primary-text-color`,
//! `--secondary-text-color`, `--search-bar-color`,
//! `--shape-corner-small`, `--motion-fast-effects`,
//! `--ui-roundness`) stay with the caller. There is no JavaScript
//! unit test for this stylesheet, so the tests below follow its
//! rules. Preserved quirks: rows repeat the list columns for
//! WebViews before Chrome 117, which lack subgrid, with the remove
//! track floored at 48px there; the name button and inputs use
//! negative inline margins to line up with the built-in engines.

/// Gap between engine list columns and rows.
pub const LIST_GAP_PX: f64 = 12.0;
/// The engine list and the add-engine row share this cap.
pub const LIST_MAX_INLINE_PX: f64 = 840.0;
/// Engine name track: `minmax(160px, 1fr)`.
pub const NAME_TRACK_MIN_PX: f64 = 160.0;
/// Engine address track: `minmax(240px, 2fr)`.
pub const URL_TRACK_MIN_PX: f64 = 240.0;
/// Remove track floor in the no-subgrid fallback:
/// `minmax(48px, max-content)`.
pub const REMOVE_TRACK_MIN_PX: f64 = 48.0;
/// At or below this container inline size the list stacks.
pub const STACKED_MAX_CONTAINER_PX: f64 = 800.0;
/// Gap between an engine toggle's switch and its name.
pub const TOGGLE_GAP_PX: f64 = 10.0;
/// Edit button minimum block size and paddings.
pub const EDIT_BUTTON_MIN_BLOCK_PX: f64 = 32.0;
pub const EDIT_BUTTON_PADDING_BLOCK_PX: f64 = 4.0;
pub const EDIT_BUTTON_PADDING_INLINE_PX: f64 = 8.0;
/// Edit button corner radius before `--ui-roundness` scales it.
pub const EDIT_BUTTON_RADIUS_PX: f64 = 16.0;
/// Primary-text share mixed into the edit button hover fill.
pub const EDIT_HOVER_MIX: f64 = 0.08;
/// Primary-text share mixed into an edit input's background.
pub const INPUT_BACKGROUND_MIX: f64 = 0.04;
/// Edit input block size; its outline is inset by the same 2px.
pub const INPUT_BLOCK_PX: f64 = 32.0;
pub const INPUT_OUTLINE_PX: f64 = 2.0;
/// Engine icon box.
pub const ENGINE_ICON_PX: f64 = 24.0;
/// Add-engine fields: `repeat(2, minmax(0, 340px)) auto`.
pub const ADD_FIELD_MAX_PX: f64 = 340.0;
pub const ADD_GAP_PX: f64 = 12.0;

/// The list's inline size: the container, capped at 840px.
pub fn list_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px.min(LIST_MAX_INLINE_PX)
}

/// Whether the stacked layout applies: container at most 800px.
pub fn stacked(container_inline_px: f64) -> bool {
    container_inline_px <= STACKED_MAX_CONTAINER_PX
}

/// The name, address, and remove track sizes in the wide layout.
/// The remove track takes its content size (floored at 48px in the
/// no-subgrid fallback); name and address split the rest 1fr to
/// 2fr above their 160px and 240px minima.
pub fn engine_tracks_px(container_inline_px: f64, remove_content_px: f64) -> (f64, f64, f64) {
    let remove = remove_content_px.max(REMOVE_TRACK_MIN_PX);
    let free = list_inline_px(container_inline_px) - 2.0 * LIST_GAP_PX - remove;
    let mins = NAME_TRACK_MIN_PX + URL_TRACK_MIN_PX;
    if free <= mins {
        return (NAME_TRACK_MIN_PX, URL_TRACK_MIN_PX, remove);
    }
    let mut name = (free / 3.0).max(NAME_TRACK_MIN_PX);
    let mut url = free - name;
    if url < URL_TRACK_MIN_PX {
        url = URL_TRACK_MIN_PX;
        name = free - url;
    }
    (name, url, remove)
}

/// One add-engine field's inline size: two fields capped at 340px
/// share what the button and gaps leave; stacked, a field is
/// `min(340px, 100%)` of the container.
pub fn add_field_inline_px(container_inline_px: f64, button_inline_px: f64) -> f64 {
    if stacked(container_inline_px) {
        return ADD_FIELD_MAX_PX.min(container_inline_px);
    }
    let share = (container_inline_px - button_inline_px - 2.0 * ADD_GAP_PX) / 2.0;
    share.clamp(0.0, ADD_FIELD_MAX_PX)
}

/// The edit button's corner radius: `calc(16px * var(--ui-roundness))`.
pub fn edit_button_radius_px(ui_roundness: f64) -> f64 {
    EDIT_BUTTON_RADIUS_PX * ui_roundness
}

/// The edit button's pencil icon opacity: shown on hover or
/// keyboard focus, hidden otherwise.
pub fn edit_icon_opacity(hover: bool, focus_visible: bool) -> f64 {
    if hover || focus_visible {
        1.0
    } else {
        0.0
    }
}

/// The name button's inline-start margin: pulled back 24px so the
/// name lines up with the built-in engines' names.
pub fn name_button_margin_inline_start_px() -> f64 {
    -24.0
}

/// The address button's inline-start margin, and the address
/// input's: -8px wide, 0 stacked.
pub fn url_margin_inline_start_px(container_inline_px: f64) -> f64 {
    if stacked(container_inline_px) {
        0.0
    } else {
        -8.0
    }
}

/// The name input's inline-start margin, keeping its outline clear
/// of the switch.
pub fn name_input_margin_inline_start_px() -> f64 {
    -18.0
}

/// The address input's inline size: its track plus 8px wide, so
/// its text stays where the address was; `min(340px, 100%)`
/// stacked.
pub fn url_input_inline_px(container_inline_px: f64, track_inline_px: f64) -> f64 {
    if stacked(container_inline_px) {
        ADD_FIELD_MAX_PX.min(container_inline_px)
    } else {
        track_inline_px + 8.0
    }
}

/// The edit input's content block size: 32px with no border; the
/// 2px outline sits inside via a -2px offset.
pub fn input_content_block_px() -> f64 {
    INPUT_BLOCK_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_caps_at_840_and_stacks_at_800() {
        assert_eq!(list_inline_px(1000.0), 840.0);
        assert_eq!(list_inline_px(700.0), 700.0);
        assert!(stacked(800.0));
        assert!(!stacked(801.0));
    }

    #[test]
    fn tracks_split_one_to_two_above_the_minima() {
        // 840 - 24 gap - 48 remove = 768 free, split 256 / 512.
        assert_eq!(engine_tracks_px(1000.0, 0.0), (256.0, 512.0, 48.0));
        // A wider remove button takes its content size.
        assert_eq!(engine_tracks_px(840.0, 96.0), (240.0, 480.0, 96.0));
        // Too narrow: both tracks hold their minima and overflow.
        assert_eq!(engine_tracks_px(400.0, 48.0), (160.0, 240.0, 48.0));
    }

    #[test]
    fn add_fields_cap_at_340_and_stack_full_width() {
        assert_eq!(add_field_inline_px(840.0, 120.0), 340.0);
        assert_eq!(add_field_inline_px(850.0, 200.0), 313.0);
        assert_eq!(add_field_inline_px(800.0, 100.0), 340.0);
        assert_eq!(add_field_inline_px(300.0, 100.0), 300.0);
    }

    #[test]
    fn edit_controls_follow_their_rules() {
        assert_eq!(edit_button_radius_px(0.5), 8.0);
        assert_eq!(edit_icon_opacity(true, false), 1.0);
        assert_eq!(edit_icon_opacity(false, true), 1.0);
        assert_eq!(edit_icon_opacity(false, false), 0.0);
        assert_eq!(name_button_margin_inline_start_px(), -24.0);
        assert_eq!(name_input_margin_inline_start_px(), -18.0);
        assert_eq!(input_content_block_px(), 32.0);
    }

    #[test]
    fn url_offsets_drop_when_stacked() {
        assert_eq!(url_margin_inline_start_px(900.0), -8.0);
        assert_eq!(url_margin_inline_start_px(800.0), 0.0);
        assert_eq!(url_input_inline_px(900.0, 512.0), 520.0);
        assert_eq!(url_input_inline_px(500.0, 512.0), 340.0);
        assert_eq!(url_input_inline_px(300.0, 512.0), 300.0);
    }
}
