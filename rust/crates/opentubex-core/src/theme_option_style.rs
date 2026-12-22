//! The stylesheet geometry of `themeOption.css`
//! (`src/renderer/components/Settings/Appearance/themeOption.css`),
//! the theme preview radios shared by the gallery and tutorial.
//!
//! Caller boundary: Vue rendering, radio state, and theme tokens
//! stay with the caller; the preview is the control and the radio
//! stays for keyboard and screen readers. No JavaScript unit test
//! covers this stylesheet, so the tests follow its rules.

/// `.themeOption` column gap in px.
pub const OPTION_GAP_PX: f64 = 8.0;
/// Hidden radio `z-index` above the preview.
pub const RADIO_Z_INDEX: i64 = 1;
/// `.optionPreview` resting outline width in px.
pub const PREVIEW_OUTLINE_PX: f64 = 1.0;
/// Hover outline width in px.
pub const PREVIEW_OUTLINE_HOVER_PX: f64 = 2.0;
/// Checked and focus-visible outline width in px.
pub const PREVIEW_OUTLINE_ACTIVE_PX: f64 = 3.0;
/// Checked outline offset in px.
pub const PREVIEW_OUTLINE_OFFSET_CHECKED_PX: f64 = 2.0;
/// Focus-visible outline offset in px, outside the checked ring.
pub const PREVIEW_OUTLINE_OFFSET_FOCUS_PX: f64 = 4.0;
/// `.optionName` font weight when checked.
pub const OPTION_NAME_WEIGHT_CHECKED: u32 = 600;

/// Outline width for the preview state. Checked and focus-visible
/// win over hover because their rules come later at equal or
/// higher specificity.
pub fn preview_outline_px(hover: bool, checked: bool, focus_visible: bool) -> f64 {
    if checked || focus_visible {
        PREVIEW_OUTLINE_ACTIVE_PX
    } else if hover {
        PREVIEW_OUTLINE_HOVER_PX
    } else {
        PREVIEW_OUTLINE_PX
    }
}

/// Outline offset: focus-visible (4px) wins over checked (2px)
/// because its rule is later; resting and hover have no offset.
pub fn preview_outline_offset_px(checked: bool, focus_visible: bool) -> f64 {
    if focus_visible {
        PREVIEW_OUTLINE_OFFSET_FOCUS_PX
    } else if checked {
        PREVIEW_OUTLINE_OFFSET_CHECKED_PX
    } else {
        0.0
    }
}

/// Total block size of preview, gap, and name.
pub fn option_block_px(preview_block_px: f64, name_block_px: f64) -> f64 {
    preview_block_px.max(0.0) + OPTION_GAP_PX + name_block_px.max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outline_state_precedence() {
        assert_eq!(preview_outline_px(false, false, false), 1.0);
        assert_eq!(preview_outline_px(true, false, false), 2.0);
        assert_eq!(preview_outline_px(true, true, false), 3.0);
        assert_eq!(preview_outline_px(false, false, true), 3.0);
    }

    #[test]
    fn outline_offset_and_total() {
        assert_eq!(preview_outline_offset_px(false, false), 0.0);
        assert_eq!(preview_outline_offset_px(true, false), 2.0);
        assert_eq!(preview_outline_offset_px(true, true), 4.0);
        assert_eq!(option_block_px(90.0, 20.0), 118.0);
    }
}
